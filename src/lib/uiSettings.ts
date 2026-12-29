import { isMacPlatform } from './imageDrop';
import { deferSplitterClose } from './splitterGuard';
import { SETTINGS_EVENTS, currentWindowLabel, isModelPickerPage, isSettingsChange } from './settingsEvents';

/** Browser preferences must remain device-local, including before initialization. */
export const isDesktopUiSettings = () => import.meta.env.VITE_TARGET !== 'web' && '__TAURI_INTERNALS__' in window;

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const transport = await import('./transport');
  return transport.invoke<T>(command, args);
}

interface Settings {
  schema_version: number;
  migrated_from_webview: boolean;
  values: Record<string, string>;
  /** The clock of the latest change per key and who made it (see `stamps`); only the desktop backend sends it. */
  revisions?: Record<string, [number, string]>;
}

let values: Record<string, string> | null = null;
let initialization: Promise<void> | null = null;
let writes = Promise.resolve();
let ready = false;
let backendWritable = true;
const pending = new Map<string, string | null>();
type SettingsError = 'uiSettingsInvalid' | 'uiSettingsUnavailable';
let error: SettingsError | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
const queued = new Map<string, string | null>();
// The write that is on its way to the backend right now, and values the other window announced for a key while it was.
let inFlightKey: string | undefined;
const adoptedWhileWriting = new Map<string, string | null>();
// A logical clock (Lamport) orders changes of the same key made in the two windows: every change gets the next
// number, every announcement carries it, and a window that receives one moves its clock past it. Of two changes the
// higher number wins; the same number (made at the same time) is decided by the window name, the same way in both.
let clock = 0;
let stamps = new Map<string, { rev: number; source: string }>();
const beats = (a: { rev: number; source: string }, b: { rev: number; source: string }) => a.rev !== b.rev ? a.rev > b.rev : a.source > b.source;
let detachClose: (() => void) | undefined;
let detachPeer: (() => void) | undefined;
// A change is announced to the other window only while one can exist: always from the settings window (the main
// window is there), from the main window once a settings window reported itself.
const peerExpected = () => currentWindowLabel() === 'settings';
let peerSeen = false;
/** The main window calls this when a settings window announced itself; from then on its changes are announced too. */
export function expectSettingsPeer() { peerSeen = true; }
let failureEpisode = false;
const bootKeys = new Set(['3mf-katalog-theme', '3mf-katalog-language', '3mf-katalog-density']);
function cache(key: string, value: string | null) {
  try { if (value === null) localStorage.removeItem(key); else localStorage.setItem(key, value); } catch { /* Memory remains usable when storage is blocked. */ }
}
function cacheBootValues(authoritative = false) {
  for (const key of bootKeys) {
    if (values?.[key] !== undefined) cache(key, values[key]);
    else if (authoritative) cache(key, null);
  }
}
function acceptSettings(settings: Settings, authoritative = settings.migrated_from_webview, atReload?: typeof stamps) {
  backendWritable = settings.schema_version === 1;
  if (!backendWritable) {
    values = legacyValues();
    failed({ message: 'uiSettingsInvalid' });
    return;
  }
  const nextValues = { ...settings.values };
  // Continue the order of the window that stayed: a settings window opened later starts from the backend's table,
  // not from zero, so its changes are never older than changes the main window made before it opened.
  snapshotOk = true;
  const nextStamps: typeof stamps = new Map();
  for (const [key, entry] of Object.entries(settings.revisions ?? {})) {
    if (Array.isArray(entry) && typeof entry[0] === 'number' && typeof entry[1] === 'string') {
      nextStamps.set(key, { rev: entry[0], source: entry[1] });
      clock = Math.max(clock, entry[0]);
    }
  }
  if (atReload) {
    // Each edit or adoption replaces its stamp, even when another key already advanced the clock.
    for (const [key, stamp] of stamps) {
      if (stamp === atReload.get(key)) continue;
      const stored = nextStamps.get(key);
      if (stored && beats(stored, stamp)) {
        queued.delete(key);
        pending.delete(key);
        continue;
      }
      nextStamps.set(key, stamp);
      if (values?.[key] === undefined) delete nextValues[key]; else nextValues[key] = values[key];
    }
  }
  values = nextValues;
  stamps = nextStamps;
  failureEpisode = false;
  cacheBootValues(authoritative);
}
const listeners = new Set<() => void>();
const notify = () => listeners.forEach(listener => listener());
export const subscribeUiSettings = (listener: () => void) => { listeners.add(listener); return () => { listeners.delete(listener); }; };
export const getUiSettingsError = () => isDesktopUiSettings() ? error : null;
export function clearUiSettingsError() { error = null; notify(); }
function failed(cause?: unknown) {
  if (!failureEpisode) {
    failureEpisode = true;
    error = typeof cause === 'object' && cause !== null && 'message' in cause && cause.message === 'uiSettingsInvalid' ? 'uiSettingsInvalid' : 'uiSettingsUnavailable';
    notify();
  }
}
const RESTORE_ERROR_KEY = '3mf-ui-settings-restore-error';
export function reportUiSettingsRestoreError(cause?: unknown) {
  if (!isDesktopUiSettings()) return;
  failed(cause);
  // Catalog replacement requires a reload; carry its settings warning across that reload only.
  try { sessionStorage.setItem(RESTORE_ERROR_KEY, error ?? 'uiSettingsUnavailable'); } catch { /* The current session still shows the error. */ }
}

function legacyValues(): Record<string, string> {
  const result: Record<string, string> = {};
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (key?.startsWith('3mf-katalog-') && !key.startsWith('3mf-katalog-preview-attempt:') && key !== '3mf-katalog-slicers') {
        const value = localStorage.getItem(key);
        if (value !== null) result[key] = value;
      }
    }
  } catch { /* A blocked WebView store must not prevent startup. */ }
  return result;
}

// Whether the backend's snapshot (values and clocks) was read; until it was, writes carry no clock, so the backend
// takes them as they come (last writer wins) instead of refusing them against a clock this window never saw.
let snapshotOk = false;
// What the other window announced while the snapshot was being read: replayed afterwards, ordered by clock.
const buffered: { key: string; value: string | null; rev?: number; source: string }[] = [];
/** The two windows keep one set of preferences: what the other one changes arrives here as an event. Subscribes before the snapshot is read. */
async function listenPeer() {
  try {
    const { listen } = await import('./events');
    detachPeer = await listen(SETTINGS_EVENTS.changed, event => {
      const change = event.payload;
      if (!isSettingsChange(change) || change.kind !== 'ui' || change.source === currentWindowLabel()) return;
      if (ready) adopt(change.key, change.value, change.rev, change.source);
      else buffered.push({ key: change.key, value: change.value, rev: change.rev, source: change.source });
    });
  } catch (cause) { console.warn('[ui-settings] listening for the other window failed:', cause); }
}

/** Called before mounting the catalog so hook initializers see the backend snapshot. */
export function initializeUiSettings(): Promise<void> {
  if (!isDesktopUiSettings()) return Promise.resolve();
  if (initialization) return initialization;
  try {
    const restoredError = sessionStorage.getItem(RESTORE_ERROR_KEY);
    if (restoredError) error = restoredError === 'uiSettingsInvalid' ? 'uiSettingsInvalid' : 'uiSettingsUnavailable';
    sessionStorage.removeItem(RESTORE_ERROR_KEY);
  } catch { /* A blocked session store must not prevent startup. */ }
  const fallback = legacyValues();
  initialization = (async () => {
    const startedAt = Date.now();
    await listenPeer();
    try {
      let settings = await withDeadline(invoke<Settings>('get_ui_settings'), 3000);
      if (settings.schema_version === 1 && !settings.migrated_from_webview && !isModelPickerPage()) settings = await withDeadline(invoke<Settings>('migrate_ui_settings', { values: migrationValues(fallback) }), Math.max(0, 3000 - (Date.now() - startedAt)));
      acceptSettings(settings);
    } catch (cause) {
      values = fallback;
      failed(cause);
    }
    values ??= fallback;
    cacheBootValues();
    ready = true;
    for (const [key, value] of pending) {
      if (value === null) delete values[key]; else values[key] = value;
      if (!backendWritable || bootKeys.has(key)) cache(key, value);
      if (backendWritable) queued.set(key, value);
    }
    schedule();
    pending.clear();
    attachLifecycle();
    for (const item of buffered.splice(0)) adopt(item.key, item.value, item.rev, item.source);
    notify();
  })();
  return initialization;
}

export const uiSettings = {
  getItem(key: string): string | null {
    if (isDesktopUiSettings() && values !== null) return values[key] ?? null;
    try { return localStorage.getItem(key); } catch { return null; }
  },
  setItem(key: string, value: string) { change(key, value); },
  removeItem(key: string) { change(key, null); },
};
/** Tells the other window which preference changed, so it shows the new value at once. Never throws. */
function announce(key: string, value: string | null, rev: number) {
  if (!(peerSeen || peerExpected())) return;
  void import('./events')
    .then(({ emit }) => emit(SETTINGS_EVENTS.changed, { source: currentWindowLabel(), kind: 'ui', key, value, rev }))
    .catch(error => console.warn('[ui-settings] announcing the change failed:', error));
}
/**
 * A change made in the other window: adopt it without writing it again (that window persists it). Of two changes of the
 * same key the one with the higher clock wins (see `stamps`): a change of this window that is newer, or equal and won on
 * the window name, stays and keeps its write (the other window adopts it the same way); an older one still waiting for
 * its turn is dropped, and one already on its way is followed by a write of the adopted value. An announcement without
 * a clock never overrides a change of this window. Every write carries its clock and the backend refuses to let an
 * older change overwrite a newer one, so the stored value is the winner whatever order the writes arrive in.
 */
function adopt(key: string, value: string | null, rev?: number, source: string = 'main') {
  values ??= legacyValues();
  if (rev !== undefined) clock = Math.max(clock, rev);
  const own = stamps.get(key);
  const remote = { rev: rev ?? 0, source };
  const ownIsLocal = own?.source === currentWindowLabel();
  if (own && (ownIsLocal ? rev === undefined || beats(own, remote) : rev !== undefined && beats(own, remote))) return;
  stamps.set(key, remote);
  queued.delete(key);
  pending.delete(key);
  if (inFlightKey === key) adoptedWhileWriting.set(key, value);
  if ((values[key] ?? null) === value) return;
  if (value === null) delete values[key]; else values[key] = value;
  if (!backendWritable || bootKeys.has(key)) cache(key, value);
  notify();
}
function change(key: string, value: string | null) {
  if (!isDesktopUiSettings()) { cache(key, value); notify(); return; }
  values ??= legacyValues();
  if ((values[key] ?? null) === value) return;
  // The model picker may not store settings: a choice made there holds until it closes.
  if (isModelPickerPage()) { if (value === null) delete values[key]; else values[key] = value; notify(); return; }
  adoptedWhileWriting.delete(key);
  const rev = ++clock;
  stamps.set(key, { rev, source: currentWindowLabel() });
  if (value === null) delete values[key]; else values[key] = value;
  if (!backendWritable || bootKeys.has(key)) cache(key, value);
  notify();
  announce(key, value, rev);
  if (!backendWritable) return;
  // Serial writes preserve rapid changes to the same key; a failed write never blocks later ones.
  if (!ready) { pending.set(key, value); return; }
  queued.set(key, value);
  schedule();
}
function schedule() {
  clearTimeout(timer);
  if (ready && queued.size) timer = setTimeout(() => { void flushUiSettings(); }, 300);
}
export async function flushUiSettings() {
  if (!isDesktopUiSettings() || !backendWritable) return;
  clearTimeout(timer);
  const drain = async () => {
    while (queued.size) {
      const [key, value] = queued.entries().next().value!;
      queued.delete(key);
      inFlightKey = key;
      try {
        const stamp = snapshotOk ? stamps.get(key) : undefined;
        const applied = await invoke<boolean | void>('set_ui_setting', stamp ? { key, value, rev: stamp.rev, source: stamp.source } : { key, value });
        // The backend holds a newer change than this one (the other window's): show what is stored instead.
        if (applied === false) void reloadUiSettings(true).catch(failed);
        failureEpisode = false;
      } catch (cause) { failed(cause); }
      inFlightKey = undefined;
      // The other window announced a newer value while this write ran: write that one after it (unless this window changed it again since).
      if (adoptedWhileWriting.has(key)) {
        if (!queued.has(key)) queued.set(key, adoptedWhileWriting.get(key) ?? null);
        adoptedWhileWriting.delete(key);
      }
    }
  };
  writes = writes.then(drain);
  await writes;
}
async function withDeadline<T>(operation: Promise<T>, milliseconds = 500): Promise<T> {
  let deadline: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([operation, new Promise<never>((_, reject) => {
      deadline = setTimeout(() => reject({ message: 'uiSettingsUnavailable' }), milliseconds);
    })]);
  } finally { clearTimeout(deadline); }
}
/** Restart must not strand the debounce queue or wait indefinitely for stalled storage. */
export async function flushUiSettingsBeforeRestart() {
  try { await withDeadline(flushUiSettings(), 1500); }
  catch (cause) { failed(cause); }
}
function leaving() { void flushUiSettings(); }
function visibilityChanged() { if (document.visibilityState === 'hidden') leaving(); }
async function flushBeforeClose() {
  try { await withDeadline(flushUiSettings(), 1000); }
  catch (cause) { failed(cause); }
}

// The app can mount before or after the native menu is installed.
let macSettings: { text: string; open: () => void } | undefined;
let updateMacSettings: (() => void) | undefined;

export function registerMacSettings(title: string, open: () => void) {
  const settings = { text: `${title}…`, open };
  macSettings = settings;
  updateMacSettings?.();
  return () => { if (macSettings === settings) macSettings = undefined; };
}

// Tauri's predefined macOS Quit calls terminate: directly, bypassing CloseRequested.
// Keep the default menu and its label, replacing only the final application item.
async function installMacQuit(quit: () => void) {
  const { Menu, MenuItem, Submenu, PredefinedMenuItem } = await import('@tauri-apps/api/menu');
  const menu = await Menu.default();
  const [app] = await menu.items();
  if (!(app instanceof Submenu)) throw new Error('Missing macOS application menu');
  const items = await app.items();
  const original = items[items.length - 1];
  if (!(original instanceof PredefinedMenuItem)) throw new Error('Missing macOS Quit item');
  const replacement = await MenuItem.new({ text: await original.text(), accelerator: 'Cmd+Q', action: quit });
  await app.remove(original);
  await app.append(replacement);
  const previous = await menu.setAsAppMenu();
  await previous?.close();

  let item: ReturnType<typeof MenuItem.new> | undefined;
  updateMacSettings = () => {
    if (!macSettings) return;
    const { text } = macSettings;
    if (!item) {
      item = MenuItem.new({ text, accelerator: 'Cmd+,', action: () => macSettings?.open() })
        .then(async settings => {
          await app.insert(settings, 1);
          // Tauri inserts arrays one item at a time. A failed separator must
          // not make the next registration insert Settings a second time.
          await app.insert({ item: 'Separator' }, 1)
            .catch(cause => console.warn('Could not insert macOS Settings separator', cause));
          return settings;
        });
      void item.catch(cause => {
        item = undefined;
        console.warn('Could not insert macOS Settings item', cause);
      });
    } else {
      void item.then(settings => settings.setText(text))
        .catch(cause => console.warn('Could not update macOS Settings item', cause));
    }
  };
  updateMacSettings();
}

function attachLifecycle() {
  window.addEventListener('pagehide', leaving);
  document.addEventListener('visibilitychange', visibilityChanged);
  if (import.meta.env.VITE_TARGET !== 'web' && '__TAURI_INTERNALS__' in window) {
    // The other windows decide about their own closing (the settings may ask a question first) and never hide in the tray.
    if (currentWindowLabel() !== 'main') return;
    void import('@tauri-apps/api/window').then(async ({ getCurrentWindow }) => {
      const win = getCurrentWindow();
      const destroy = () => { void win.destroy().catch(cause => console.error('Could not close main window', cause)); };
      if (isMacPlatform()) {
        void installMacQuit(() => {
          // Cmd+Q destroys directly, bypassing the native CloseRequested snapshot.
          const quit = () => {
            void Promise.all([flushBeforeClose(), withDeadline(invoke('save_main_window_state')).catch(failed)]).then(destroy);
          };
          if (!deferSplitterClose(quit)) quit();
        }).catch(cause => console.warn('Could not install macOS Quit handler', cause));
      }
      detachClose = await win.onCloseRequested(async (event) => {
        // Best-effort persistence must not veto the native close decision.
        await flushBeforeClose();
        // The backend has already hidden the window for "minimize to tray". Without a veto here the
        // JS wrapper destroys the window after this handler returns, which quits the app.
        try {
          const behavior = await invoke<{ action?: string; trayAvailable?: boolean } | null>('get_close_behavior');
          if (behavior?.action === 'tray' && behavior.trayAvailable === true) {
            event.preventDefault();
            return;
          }
        } catch { /* still protect an unsaved result when the tray query fails */ }
        // Closing this window takes the settings window along; let it store its last change first.
        try { await invoke('wait_for_settings_flush'); } catch { /* closing must not depend on it */ }
        if (deferSplitterClose(destroy)) event.preventDefault();
      });
    }).catch(failed);
  }
}
// Bound the one-shot IPC migration; the backend also accounts for existing values.
function migrationValues(legacy: Record<string, string>): Record<string, string> {
  const result: Record<string, string> = {};
  const bytes = (v: unknown) => new TextEncoder().encode(JSON.stringify(v)).length;
  for (const [key, value] of Object.entries(legacy).sort((a, b) => bytes(a) - bytes(b))) {
    if (new TextEncoder().encode(value).length > (['3mf-katalog-sidebar-expanded', '3mf-katalog-collapsed-folders'].includes(key) ? 262144 : 65536)) continue;
    result[key] = value;
    if (bytes({ values: result }) > 1024 * 1024) delete result[key];
  }
  return result;
}
/** `keepNewer`: the reload answers a rejected write, so changes made while it runs stay. A restore reload replaces everything. */
export async function reloadUiSettings(keepNewer = false) {
  if (!isDesktopUiSettings()) { notify(); return; }
  const atReload = keepNewer ? new Map(stamps) : undefined;
  // Writes still waiting at the start of the read may finish before the response arrives.
  for (const key of [...queued.keys(), ...pending.keys()]) atReload?.delete(key);
  const settings = await withDeadline(invoke<Settings>('get_ui_settings'), 3000);
  acceptSettings(settings, true, atReload);
  notify();
}

/** Test isolation also exercises the synchronous fallback used before backend startup. */
export function resetUiSettings() {
  values = null;
  initialization = null;
  writes = Promise.resolve();
  error = null;
  failureEpisode = false;
  ready = false;
  backendWritable = true;
  pending.clear();
  queued.clear();
  adoptedWhileWriting.clear();
  stamps.clear();
  buffered.length = 0;
  snapshotOk = false;
  clock = 0;
  inFlightKey = undefined;
  clearTimeout(timer);
  window.removeEventListener('pagehide', leaving);
  document.removeEventListener('visibilitychange', visibilityChanged);
  detachClose?.();
  detachClose = undefined;
  macSettings = undefined;
  updateMacSettings = undefined;
  detachPeer?.();
  detachPeer = undefined;
  peerSeen = false;
}
