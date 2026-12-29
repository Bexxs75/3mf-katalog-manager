import { registerSplitterCloseGuard } from './splitterGuard';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { registerMacSettings, initializeUiSettings, uiSettings, flushUiSettings, getUiSettingsError, reportUiSettingsRestoreError, resetUiSettings, reloadUiSettings, clearUiSettingsError } from './uiSettings';
import { useTheme } from '../hooks/useTheme';
import { useSingleKeyShortcuts } from '../hooks/useSingleKeyShortcuts';
import { useCollapsedFolders } from '../hooks/useCollapsedFolders';

const backend = vi.hoisted(() => ({ invoke: vi.fn() }));
const peer = vi.hoisted(() => ({ handlers: new Map<string, (event: { payload: unknown }) => void>() }));
vi.mock('./transport', () => backend);
vi.mock('./events', () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => { peer.handlers.set(name, handler); return () => peer.handlers.delete(name); },
  emit: async () => {},
}));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ onCloseRequested: async () => () => {} }) }));
afterEach(() => { vi.unstubAllGlobals(); vi.unstubAllEnvs(); });
const snapshot = (values: Record<string, string>, migrated = true, revisions?: Record<string, [number, string]>) => ({ schema_version: 1, migrated_from_webview: migrated, values, ...(revisions ? { revisions } : {}) });
beforeEach(() => { vi.stubGlobal('__TAURI_INTERNALS__', {}); localStorage.clear(); sessionStorage.clear(); backend.invoke.mockReset(); });

it('loads once and migrates all namespaced legacy values in one call without deleting them', async () => {
  localStorage.setItem('3mf-katalog-theme', 'dark');
  localStorage.setItem('3mf-katalog-preview-attempt:42', '1');
  localStorage.setItem('unrelated', 'leave');
  localStorage.setItem('3mf-katalog-slicers', '/opt/old-slicer');
  backend.invoke.mockResolvedValueOnce(snapshot({}, false)).mockResolvedValueOnce(snapshot({ '3mf-katalog-theme': 'dark' }));
  await Promise.all([initializeUiSettings(), initializeUiSettings()]);
  expect(backend.invoke.mock.calls).toEqual([
    ['get_ui_settings', undefined],
    ['migrate_ui_settings', { values: { '3mf-katalog-theme': 'dark' } }],
  ]);
  expect(localStorage.getItem('3mf-katalog-theme')).toBe('dark');
  expect(localStorage.getItem('unrelated')).toBe('leave');
});

it('initializes hooks from the backend instead of stale browser defaults', async () => {
  localStorage.setItem('3mf-katalog-theme', 'dark');
  backend.invoke.mockResolvedValue(snapshot({ '3mf-katalog-theme': 'white', '3mf-katalog-single-key-shortcuts': 'false', '3mf-katalog-collapsed-folders': '["a"]' }));
  await initializeUiSettings();
  expect(renderHook(useTheme).result.current.setting).toBe('white');
  expect(renderHook(useSingleKeyShortcuts).result.current[0]).toBe(false);
  expect(renderHook(useCollapsedFolders).result.current.isCollapsed('a')).toBe(true);
  expect(backend.invoke).not.toHaveBeenCalledWith('migrate_ui_settings', expect.anything());
  await flushUiSettings();
});

it('falls back on startup failure and retains memory changes after failed writes', async () => {
  localStorage.setItem('3mf-katalog-theme', 'dark');
  backend.invoke.mockRejectedValue({ message: 'uiSettingsUnavailable', expected: true });
  await initializeUiSettings();
  const { result } = renderHook(useTheme);
  expect(result.current.setting).toBe('dark');
  act(() => result.current.setTheme('slate'));
  await flushUiSettings();
  expect(result.current.setting).toBe('slate');
  expect(uiSettings.getItem('3mf-katalog-theme')).toBe('slate');
  expect(localStorage.getItem('3mf-katalog-theme')).toBe('slate');
  expect(getUiSettingsError()).toBe('uiSettingsUnavailable');
});

it('serializes writes, continues after rejection, and sends removals explicitly', async () => {
  backend.invoke.mockResolvedValueOnce(snapshot({})).mockRejectedValueOnce('full').mockResolvedValue(undefined);
  await initializeUiSettings();
  uiSettings.setItem('3mf-katalog-theme', 'dark');
  await flushUiSettings();
  uiSettings.setItem('3mf-katalog-theme', 'white');
  await flushUiSettings();
  uiSettings.removeItem('3mf-katalog-theme');
  await flushUiSettings();
  expect(backend.invoke.mock.calls.slice(1)).toEqual([
    ['set_ui_setting', { key: '3mf-katalog-theme', value: 'dark', rev: expect.any(Number), source: 'main' }],
    ['set_ui_setting', { key: '3mf-katalog-theme', value: 'white', rev: expect.any(Number), source: 'main' }],
    ['set_ui_setting', { key: '3mf-katalog-theme', value: null, rev: expect.any(Number), source: 'main' }],
  ]);
  expect(uiSettings.getItem('3mf-katalog-theme')).toBeNull();
});

it.each(['uiSettingsInvalid', 'uiSettingsUnavailable'])('carries the %s restore warning across the required catalog reload once', async code => {
  reportUiSettingsRestoreError({ message: code });
  resetUiSettings();
  backend.invoke.mockResolvedValue(snapshot({}));
  await initializeUiSettings();
  expect(getUiSettingsError()).toBe(code);
  resetUiSettings();
  await initializeUiSettings();
  expect(getUiSettingsError()).toBeNull();
});

it('keeps the synchronous boot cache current on load, change, removal and reload', async () => {
  backend.invoke.mockResolvedValue(snapshot({ '3mf-katalog-theme': 'white', '3mf-katalog-language': 'fr', '3mf-katalog-density': 'comfort' }));
  await initializeUiSettings();
  expect(localStorage.getItem('3mf-katalog-language')).toBe('fr');
  expect(localStorage.getItem('3mf-katalog-density')).toBe('comfort');
  uiSettings.setItem('3mf-katalog-theme', 'dark');
  const { default: boot } = await import('../../public/theme-init.js?raw');
  new Function(boot)();
  expect(document.documentElement.dataset.app).toBe('dark');
  await flushUiSettings();
  await reloadUiSettings();
  expect(localStorage.getItem('3mf-katalog-theme')).toBe('white');
  uiSettings.removeItem('3mf-katalog-language');
  expect(localStorage.getItem('3mf-katalog-language')).toBeNull();
  await flushUiSettings();
});

it.each([false, true])('uses only live browser storage without a Tauri runtime (web build %s)', async webBuild => {
  vi.unstubAllGlobals();
  if (webBuild) vi.stubEnv('VITE_TARGET', 'web');
  backend.invoke.mockRejectedValue(new Error('must not invoke'));
  localStorage.setItem('3mf-katalog-language', 'fr');
  sessionStorage.setItem('3mf-ui-settings-restore-error', 'uiSettingsInvalid');
  expect(uiSettings.getItem('3mf-katalog-language')).toBe('fr');
  uiSettings.setItem('3mf-katalog-theme', 'dark');
  await initializeUiSettings();
  uiSettings.setItem('3mf-katalog-sidebar-width', '300');
  uiSettings.setItem('3mf-katalog-last-seen-version', '0.18.4');
  await flushUiSettings();
  await reloadUiSettings();
  reportUiSettingsRestoreError({ message: 'uiSettingsInvalid' });
  expect(localStorage.getItem('3mf-katalog-theme')).toBe('dark');
  expect(localStorage.getItem('3mf-katalog-sidebar-width')).toBe('300');
  expect(localStorage.getItem('3mf-katalog-last-seen-version')).toBe('0.18.4');
  localStorage.setItem('3mf-katalog-language', 'es');
  expect(uiSettings.getItem('3mf-katalog-language')).toBe('es');
  uiSettings.removeItem('3mf-katalog-sidebar-width');
  expect(localStorage.getItem('3mf-katalog-sidebar-width')).toBeNull();
  expect(getUiSettingsError()).toBeNull();
  expect(backend.invoke).not.toHaveBeenCalled();
});

it('preserves legacy preferences for future schemas and never writes their backend file', async () => {
  localStorage.setItem('3mf-katalog-theme', 'dark');
  localStorage.setItem('3mf-katalog-language', 'fr');
  localStorage.setItem('3mf-katalog-sidebar-width', '300');
  backend.invoke.mockResolvedValue({ ...snapshot({}, false), schema_version: 2 });
  await initializeUiSettings();
  expect(uiSettings.getItem('3mf-katalog-theme')).toBe('dark');
  expect(uiSettings.getItem('3mf-katalog-language')).toBe('fr');
  expect(uiSettings.getItem('3mf-katalog-sidebar-width')).toBe('300');
  expect(getUiSettingsError()).toBe('uiSettingsInvalid');
  clearUiSettingsError();
  uiSettings.setItem('3mf-katalog-sidebar-width', '310');
  await flushUiSettings();
  expect(localStorage.getItem('3mf-katalog-sidebar-width')).toBe('310');
  expect(backend.invoke).toHaveBeenCalledTimes(1);
  expect(getUiSettingsError()).toBeNull();
});

it('debounces rapid updates, skips unchanged values, and flushes on page departure', async () => {
  vi.useFakeTimers();
  try {
    backend.invoke.mockResolvedValueOnce(snapshot({ '3mf-katalog-sidebar-width': '200' })).mockResolvedValue(undefined);
    await initializeUiSettings();
    uiSettings.setItem('3mf-katalog-sidebar-width', '200');
    await flushUiSettings();
    expect(backend.invoke).toHaveBeenCalledTimes(1);
    for (let width = 201; width < 300; width++) uiSettings.setItem('3mf-katalog-sidebar-width', String(width));
    await vi.advanceTimersByTimeAsync(299);
    expect(backend.invoke).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(backend.invoke).toHaveBeenLastCalledWith('set_ui_setting', { key: '3mf-katalog-sidebar-width', value: '299', rev: expect.any(Number), source: 'main' });
    expect(backend.invoke).toHaveBeenCalledTimes(2);
    uiSettings.setItem('3mf-katalog-sidebar-width', '310');
    window.dispatchEvent(new Event('pagehide'));
    await flushUiSettings();
    expect(backend.invoke).toHaveBeenLastCalledWith('set_ui_setting', { key: '3mf-katalog-sidebar-width', value: '310', rev: expect.any(Number), source: 'main' });
  } finally { vi.useRealTimers(); }
});

it('clears absent authoritative boot keys without mirroring other preferences', async () => {
  localStorage.setItem('3mf-katalog-theme', 'dark');
  localStorage.setItem('3mf-katalog-sidebar-width', '200');
  backend.invoke.mockResolvedValue(snapshot({}));
  await initializeUiSettings();
  expect(localStorage.getItem('3mf-katalog-theme')).toBeNull();
  uiSettings.setItem('3mf-katalog-sidebar-width', '300');
  await flushUiSettings();
  expect(localStorage.getItem('3mf-katalog-sidebar-width')).toBe('200');
});

it('bounds the single migration request and preserves the original browser values', async () => {
  for (let i = 0; i < 24; i++) localStorage.setItem(`3mf-katalog-future-${i}`, 'x'.repeat(65536));
  backend.invoke.mockResolvedValueOnce(snapshot({}, false)).mockResolvedValueOnce(snapshot({}));
  await initializeUiSettings();
  const payload = backend.invoke.mock.calls[1][1];
  expect(new TextEncoder().encode(JSON.stringify(payload)).length).toBeLessThanOrEqual(1024 * 1024);
  expect(Object.keys(payload.values).length).toBeGreaterThan(0);
  expect(localStorage.getItem('3mf-katalog-future-23')).toHaveLength(65536);
  expect(backend.invoke).toHaveBeenCalledTimes(2);
});

it('sends final user intent even when it matches a stale startup snapshot', async () => {
  backend.invoke.mockResolvedValueOnce(snapshot({ '3mf-katalog-theme': 'light' })).mockResolvedValue(undefined);
  await initializeUiSettings();
  // Another backend writer may have changed preferences after our snapshot.
  uiSettings.setItem('3mf-katalog-theme', 'dark');
  uiSettings.setItem('3mf-katalog-theme', 'light');
  await flushUiSettings();
  expect(backend.invoke).toHaveBeenLastCalledWith('set_ui_setting', { key: '3mf-katalog-theme', value: 'light', rev: expect.any(Number), source: 'main' });
});

it('migrates folder lists above 64 KiB within the dedicated limit', async () => {
  const folders = JSON.stringify(Array(2000).fill('a'.repeat(36)));
  localStorage.setItem('3mf-katalog-sidebar-expanded', folders);
  backend.invoke.mockResolvedValueOnce(snapshot({}, false)).mockResolvedValueOnce(snapshot({}));
  await initializeUiSettings();
  expect(backend.invoke).toHaveBeenLastCalledWith('migrate_ui_settings', { values: { '3mf-katalog-sidebar-expanded': folders } });
});

it.each([false, true])('never vetoes or destroys the window when close flush hangs: %s', async hangs => {
  let closeRequested!: (event: { preventDefault(): void }) => Promise<void>;
  const destroy = vi.fn();
  const onCloseRequested = vi.fn(async callback => { closeRequested = callback; return vi.fn(); });
  vi.doMock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ destroy, onCloseRequested }) }));
  try {
    backend.invoke.mockImplementation(async command => {
      if (command === 'get_ui_settings') return snapshot({});
      if (command === 'set_ui_setting') return hangs ? new Promise(() => {}) : undefined;
      if (command === 'get_close_behavior') return { action: 'exit', trayAvailable: false, supported: true, platform: 'linux' };
      throw new Error(`Unexpected command: ${command}`);
    });
    await initializeUiSettings();
    await vi.waitFor(() => expect(onCloseRequested).toHaveBeenCalled());
    vi.useFakeTimers();
    uiSettings.setItem('3mf-katalog-theme', 'dark');
    const event = { preventDefault: vi.fn() };
    const closing = closeRequested(event);
    expect(event.preventDefault).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1000);
    await closing;
    expect(event.preventDefault).not.toHaveBeenCalled();
    expect(destroy).not.toHaveBeenCalled();
    expect(backend.invoke.mock.calls.map(([command]) => command)).toEqual(['get_ui_settings', 'set_ui_setting', 'get_close_behavior', 'wait_for_settings_flush']);
  } finally { vi.useRealTimers(); vi.doUnmock('@tauri-apps/api/window'); }
});

it.each([[true, 1], [false, 0]])('vetoes the JS destroy only while the tray hides the window (tray available: %s)', async (trayAvailable, vetoes) => {
  let closeRequested!: (event: { preventDefault(): void }) => Promise<void>;
  const onCloseRequested = vi.fn(async callback => { closeRequested = callback; return vi.fn(); });
  vi.doMock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ onCloseRequested }) }));
  try {
    backend.invoke.mockImplementation(async command => {
      if (command === 'get_ui_settings') return snapshot({});
      if (command === 'get_close_behavior') return { action: 'tray', trayAvailable, supported: true, platform: 'linux' };
      throw new Error(`Unexpected command: ${command}`);
    });
    await initializeUiSettings();
    await vi.waitFor(() => expect(onCloseRequested).toHaveBeenCalled());
    const event = { preventDefault: vi.fn() };
    await closeRequested(event);
    expect(event.preventDefault).toHaveBeenCalledTimes(vetoes);
  } finally { vi.doUnmock('@tauri-apps/api/window'); }
});

it.each(['get_ui_settings', 'migrate_ui_settings'])('falls back after a stalled %s and ignores its late snapshot', async stalled => {
  vi.useFakeTimers();
  try {
    localStorage.setItem('3mf-katalog-theme', 'dark');
    let finish!: (value: unknown) => void;
    backend.invoke.mockImplementation(command => command === stalled
      ? new Promise(resolve => { finish = resolve; })
      : Promise.resolve(snapshot({}, false)));
    const initializing = initializeUiSettings();
    await vi.waitFor(() => expect(finish).toBeTypeOf('function'));
    await vi.advanceTimersByTimeAsync(3000);
    await initializing;
    expect(uiSettings.getItem('3mf-katalog-theme')).toBe('dark');
    expect(getUiSettingsError()).toBe('uiSettingsUnavailable');
    uiSettings.setItem('3mf-katalog-theme', 'white');
    finish(snapshot({ '3mf-katalog-theme': 'slate' }));
    await Promise.resolve();
    expect(uiSettings.getItem('3mf-katalog-theme')).toBe('white');
    expect(localStorage.getItem('3mf-katalog-theme')).toBe('white');
    expect(backend.invoke.mock.calls.filter(([command]) => command === 'migrate_ui_settings')).toHaveLength(stalled === 'migrate_ui_settings' ? 1 : 0);
  } finally { vi.useRealTimers(); }
});

it('clears stale boot caches after restoring absent backend values', async () => {
  backend.invoke.mockResolvedValueOnce(snapshot({ '3mf-katalog-theme': 'dark', '3mf-katalog-language': 'fr', '3mf-katalog-density': 'compact' })).mockResolvedValue(snapshot({}));
  await initializeUiSettings();
  await reloadUiSettings();
  for (const suffix of ['theme', 'language', 'density']) expect(localStorage.getItem(`3mf-katalog-${suffix}`)).toBeNull();
});

it('shares the startup deadline between reading and migration', async () => {
  vi.useFakeTimers();
  try {
    let read!: (value: unknown) => void;
    backend.invoke.mockImplementation(command => command === 'get_ui_settings'
      ? new Promise(resolve => { read = resolve; }) : new Promise(() => {}));
    const starting = initializeUiSettings();
    await vi.waitFor(() => expect(read).toBeTypeOf('function'));
    await vi.advanceTimersByTimeAsync(2000);
    read(snapshot({}, false));
    await vi.waitFor(() => expect(backend.invoke).toHaveBeenCalledWith('migrate_ui_settings', expect.anything()));
    await vi.advanceTimersByTimeAsync(1000);
    await starting;
    expect(getUiSettingsError()).toBe('uiSettingsUnavailable');
  } finally { vi.useRealTimers(); }
});

describe('a change from the other window against a write of this one', () => {
  // `rev` is the clock of the other window's change; without it the announcement is unversioned.
  const peerChange = (key: string, value: string | null, rev?: number) => {
    const handler = peer.handlers.get('settings-changed');
    handler?.({ payload: { source: 'settings', kind: 'ui', key, value, ...(rev === undefined ? {} : { rev }) } });
  };
  const writes = (key: string) => backend.invoke.mock.calls.filter(([command, args]) => command === 'set_ui_setting' && args.key === key).map(([, args]) => args.value);
  beforeEach(() => { peer.handlers.clear(); });

  describe('reload after a rejected write', () => {
    const key = '3mf-katalog-theme';
    afterEach(() => { vi.useRealTimers(); });

    async function startReload() {
      vi.useFakeTimers();
      let answer!: (result: ReturnType<typeof snapshot>) => void;
      const response = new Promise<ReturnType<typeof snapshot>>(resolve => { answer = resolve; });
      let started!: () => void;
      const reading = new Promise<void>(resolve => { started = resolve; });
      backend.invoke.mockResolvedValueOnce(snapshot({})).mockResolvedValueOnce(false)
        .mockImplementationOnce(() => { started(); return response; }).mockResolvedValue(true);
      await initializeUiSettings();
      uiSettings.setItem(key, 'dark');
      await flushUiSettings();
      await reading;
      expect(backend.invoke.mock.calls.slice(1)).toEqual([
        ['set_ui_setting', { key, value: 'dark', rev: 1, source: 'main' }],
        ['get_ui_settings', undefined],
      ]);
      return async () => {
        answer(snapshot({ [key]: 'white' }, true, { [key]: [20, 'settings'] }));
        await vi.advanceTimersByTimeAsync(0);
      };
    }

    it('keeps the peer value and revision adopted while the reload was pending', async () => {
      const finishReload = await startReload();
      peerChange(key, 'slate', 21);
      expect(uiSettings.getItem(key)).toBe('slate');
      await finishReload();
      expect.soft(uiSettings.getItem(key)).toBe('slate');
      // A delayed announcement of revision 20 must still lose to 21.
      peerChange(key, 'white', 20);
      expect(uiSettings.getItem(key)).toBe('slate');
    });

    it('sends a queued edit with its own revision and source after the reload', async () => {
      const finishReload = await startReload();
      peerChange(key, 'slate', 21);
      uiSettings.setItem(key, 'light');
      await finishReload();
      await flushUiSettings();
      expect(backend.invoke.mock.calls.slice(3)).toEqual([
        ['set_ui_setting', { key, value: 'light', rev: 22, source: 'main' }],
      ]);
      expect(uiSettings.getItem(key)).toBe('light');
    });
  });

  it('drops an older write that still waits in the queue (the newer change of the other window wins)', async () => {
    backend.invoke.mockResolvedValueOnce(snapshot({})).mockResolvedValue(undefined);
    await initializeUiSettings();
    await vi.waitFor(() => expect(peer.handlers.has('settings-changed')).toBe(true));
    uiSettings.setItem('3mf-katalog-theme', 'dark');
    peerChange('3mf-katalog-theme', 'light', 2);
    await flushUiSettings();
    expect(uiSettings.getItem('3mf-katalog-theme')).toBe('light');
    expect(writes('3mf-katalog-theme')).toEqual([]);
  });

  it('keeps its own waiting write when the other window announces without a clock', async () => {
    backend.invoke.mockResolvedValueOnce(snapshot({})).mockResolvedValue(undefined);
    await initializeUiSettings();
    await vi.waitFor(() => expect(peer.handlers.has('settings-changed')).toBe(true));
    uiSettings.setItem('3mf-katalog-theme', 'dark');
    peerChange('3mf-katalog-theme', 'light');
    await flushUiSettings();
    expect(uiSettings.getItem('3mf-katalog-theme')).toBe('dark');
    expect(writes('3mf-katalog-theme')).toEqual(['dark']);
  });

  describe('both windows change the same key before either announcement arrives', () => {
    // This window is the main window. Its change has clock 1; the settings window's concurrent change has clock 1 too,
    // and the tie goes to the settings window in both windows, so that both end on the same value.
    it('adopts the winner of the other window and leaves the write to it (a tie goes to the settings window)', async () => {
      backend.invoke.mockResolvedValueOnce(snapshot({})).mockResolvedValue(undefined);
      await initializeUiSettings();
      await vi.waitFor(() => expect(peer.handlers.has('settings-changed')).toBe(true));
      uiSettings.setItem('3mf-katalog-theme', 'dark');
      peerChange('3mf-katalog-theme', 'light', 1);
      await flushUiSettings();
      expect(uiSettings.getItem('3mf-katalog-theme')).toBe('light');
      expect(writes('3mf-katalog-theme')).toEqual([]);
    });

    it('keeps and writes its own change when it is the newer one, and drops the older announcement', async () => {
      backend.invoke.mockResolvedValueOnce(snapshot({})).mockResolvedValue(undefined);
      await initializeUiSettings();
      await vi.waitFor(() => expect(peer.handlers.has('settings-changed')).toBe(true));
      uiSettings.setItem('3mf-katalog-theme', 'dark');
      uiSettings.setItem('3mf-katalog-theme', 'slate'); // clock 2
      peerChange('3mf-katalog-theme', 'light', 1);
      await flushUiSettings();
      expect(uiSettings.getItem('3mf-katalog-theme')).toBe('slate');
      expect(writes('3mf-katalog-theme')).toEqual(['slate']);
    });

    it('sends the clock of each write, so the backend can keep the newer change whatever order the writes arrive in', async () => {
      backend.invoke.mockResolvedValueOnce(snapshot({})).mockResolvedValue(undefined);
      await initializeUiSettings();
      await vi.waitFor(() => expect(peer.handlers.has('settings-changed')).toBe(true));
      uiSettings.setItem('3mf-katalog-theme', 'dark');
      await flushUiSettings();
      expect(backend.invoke).toHaveBeenCalledWith('set_ui_setting', { key: '3mf-katalog-theme', value: 'dark', rev: 1, source: 'main' });
      // A value adopted while the own write was on its way is written with the clock of the adopted change.
      peerChange('3mf-katalog-theme', 'light', 2);
      await flushUiSettings();
      expect(writes('3mf-katalog-theme')).toEqual(['dark']);
    });

    it('does not write again when the other window simply changed it later', async () => {
      backend.invoke.mockResolvedValueOnce(snapshot({})).mockResolvedValue(undefined);
      await initializeUiSettings();
      await vi.waitFor(() => expect(peer.handlers.has('settings-changed')).toBe(true));
      uiSettings.setItem('3mf-katalog-theme', 'dark');
      await flushUiSettings();
      peerChange('3mf-katalog-theme', 'light', 2);
      await flushUiSettings();
      expect(uiSettings.getItem('3mf-katalog-theme')).toBe('light');
      expect(writes('3mf-katalog-theme')).toEqual(['dark']);
    });
  });

  it('writes the adopted value after an older write that was already on its way', async () => {
    let finishFirst!: () => void;
    backend.invoke.mockResolvedValueOnce(snapshot({})).mockImplementationOnce(() => new Promise<void>(resolve => { finishFirst = resolve; })).mockResolvedValue(undefined);
    await initializeUiSettings();
    await vi.waitFor(() => expect(peer.handlers.has('settings-changed')).toBe(true));
    uiSettings.setItem('3mf-katalog-theme', 'dark');
    const flushing = flushUiSettings();
    await vi.waitFor(() => expect(writes('3mf-katalog-theme')).toEqual(['dark']));
    peerChange('3mf-katalog-theme', 'light', 2);
    finishFirst();
    await flushing;
    await flushUiSettings();
    expect(writes('3mf-katalog-theme')).toEqual(['dark', 'light']);
    expect(uiSettings.getItem('3mf-katalog-theme')).toBe('light');
  });

  it('does not overwrite a newer change of this window made after the adoption', async () => {
    let finishFirst!: () => void;
    backend.invoke.mockResolvedValueOnce(snapshot({})).mockImplementationOnce(() => new Promise<void>(resolve => { finishFirst = resolve; })).mockResolvedValue(undefined);
    await initializeUiSettings();
    await vi.waitFor(() => expect(peer.handlers.has('settings-changed')).toBe(true));
    uiSettings.setItem('3mf-katalog-theme', 'dark');
    const flushing = flushUiSettings();
    await vi.waitFor(() => expect(writes('3mf-katalog-theme')).toEqual(['dark']));
    peerChange('3mf-katalog-theme', 'light', 2);
    uiSettings.setItem('3mf-katalog-theme', 'slate');
    finishFirst();
    await flushing;
    await flushUiSettings();
    expect(writes('3mf-katalog-theme')).toEqual(['dark', 'slate']);
  });
});

describe('a window opened later continues the clock of the one that stayed', () => {
  it('starts from the backend table, so its first change is newer than the earlier change of the other window', async () => {
    backend.invoke.mockResolvedValueOnce(snapshot({ '3mf-katalog-theme': 'dark' }, true, { '3mf-katalog-theme': [5, 'main'] })).mockResolvedValue(undefined);
    await initializeUiSettings();
    uiSettings.setItem('3mf-katalog-theme', 'light');
    await flushUiSettings();
    expect(backend.invoke).toHaveBeenCalledWith('set_ui_setting', { key: '3mf-katalog-theme', value: 'light', rev: 6, source: 'main' });
  });

  it('adopts an announcement of the stayed window that is newer than the table it started from', async () => {
    peer.handlers.clear();
    backend.invoke.mockResolvedValueOnce(snapshot({}, true, { '3mf-katalog-theme': [5, 'settings'] })).mockResolvedValue(undefined);
    await initializeUiSettings();
    await vi.waitFor(() => expect(peer.handlers.has('settings-changed')).toBe(true));
    peer.handlers.get('settings-changed')!({ payload: { source: 'settings', kind: 'ui', key: '3mf-katalog-theme', value: 'slate', rev: 7 } });
    expect(uiSettings.getItem('3mf-katalog-theme')).toBe('slate');
    // An announcement older than the table is not taken.
    peer.handlers.get('settings-changed')!({ payload: { source: 'settings', kind: 'ui', key: '3mf-katalog-theme', value: 'dark', rev: 3 } });
    expect(uiSettings.getItem('3mf-katalog-theme')).toBe('slate');
  });
});

describe('the start of a window against a busy backend', () => {
  it('keeps an announcement that arrives while the snapshot is being read, and orders it by its clock', async () => {
    peer.handlers.clear();
    let answer!: (value: unknown) => void;
    backend.invoke.mockImplementationOnce(() => new Promise(resolve => { answer = resolve; })).mockResolvedValue(undefined);
    const starting = initializeUiSettings();
    await vi.waitFor(() => expect(peer.handlers.has('settings-changed')).toBe(true));
    // Announced after the backend read its table, before the answer arrived here.
    peer.handlers.get('settings-changed')!({ payload: { source: 'settings', kind: 'ui', key: '3mf-katalog-theme', value: 'light', rev: 6 } });
    answer(snapshot({ '3mf-katalog-theme': 'dark' }, true, { '3mf-katalog-theme': [5, 'settings'] }));
    await starting;
    expect(uiSettings.getItem('3mf-katalog-theme')).toBe('light');
  });

  it('sends writes without a clock while the snapshot failed, and shows what is stored when the backend refuses one', async () => {
    peer.handlers.clear();
    backend.invoke.mockRejectedValueOnce({ message: 'uiSettingsUnavailable', expected: true })
      .mockResolvedValueOnce(true)
      .mockResolvedValue(snapshot({ '3mf-katalog-theme': 'dark' }, true, { '3mf-katalog-theme': [20, 'settings'] }));
    await initializeUiSettings();
    uiSettings.setItem('3mf-katalog-theme', 'light');
    await flushUiSettings();
    expect(backend.invoke).toHaveBeenCalledWith('set_ui_setting', { key: '3mf-katalog-theme', value: 'light' });
    // Later the snapshot is read again and a versioned write is refused as stale: the stored value is shown.
    backend.invoke.mockReset();
    backend.invoke.mockResolvedValueOnce(snapshot({}, true, { '3mf-katalog-theme': [20, 'settings'] })).mockResolvedValueOnce(false)
      .mockResolvedValue(snapshot({ '3mf-katalog-theme': 'dark' }, true, { '3mf-katalog-theme': [20, 'settings'] }));
    await reloadUiSettings();
    uiSettings.setItem('3mf-katalog-theme', 'slate');
    await flushUiSettings();
    await vi.waitFor(() => expect(uiSettings.getItem('3mf-katalog-theme')).toBe('dark'));
  });
});

it('vetoes main window close until the splitter approves it', async () => {
  let closeRequested!: (event: { preventDefault(): void }) => Promise<void>;
  const destroy = vi.fn().mockResolvedValue(undefined);
  const onCloseRequested = vi.fn(async callback => { closeRequested = callback; return vi.fn(); });
  vi.doMock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ destroy, onCloseRequested }) }));
  const guard = vi.fn((_proceed: () => void) => true);
  const detach = registerSplitterCloseGuard(guard);
  try {
    backend.invoke.mockResolvedValueOnce(snapshot({})).mockResolvedValue({ action: 'exit' });
    await initializeUiSettings();
    await vi.waitFor(() => expect(onCloseRequested).toHaveBeenCalled());
    const event = { preventDefault: vi.fn() };
    await closeRequested(event);
    expect(event.preventDefault).toHaveBeenCalledOnce();
    expect(destroy).not.toHaveBeenCalled();
    guard.mock.calls[0][0]();
    expect(destroy).toHaveBeenCalledOnce();
  } finally { detach(); vi.doUnmock('@tauri-apps/api/window'); }
});

it('leaves the settings window in charge of its own close', async () => {
  window.history.replaceState(null, '', '/?window=settings');
  const getCurrentWindow = vi.fn();
  vi.doMock('@tauri-apps/api/window', () => ({ getCurrentWindow }));
  try {
    backend.invoke.mockResolvedValue(snapshot({}));
    await initializeUiSettings();
    expect(getCurrentWindow).not.toHaveBeenCalled();
  } finally { vi.doUnmock('@tauri-apps/api/window'); }
});

it.each(['create', 'insert'])('retries macOS Settings after %s fails, updates it and routes Cmd+Q through the splitter', async failure => {
  vi.stubGlobal('navigator', { platform: 'MacIntel' });
  const destroy = vi.fn().mockResolvedValue(undefined);
  vi.doMock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ destroy, onCloseRequested: async () => vi.fn() }) }));
  class PredefinedMenuItem { async text() { return 'Quit Catalog'; } }
  const original = new PredefinedMenuItem();
  const append = vi.fn(), remove = vi.fn(), setAsAppMenu = vi.fn();
  const insert = vi.fn().mockResolvedValue(undefined), setText = vi.fn();
  const create = vi.fn(async (item: object) => ({ ...item, setText }));
  const warning = vi.spyOn(console, 'warn').mockImplementation(() => {});
  class Submenu { insert = insert; append = append; remove = remove; async items() { return [new PredefinedMenuItem(), original]; } }
  const menu = { items: async () => [new Submenu()], setAsAppMenu };
  vi.doMock('@tauri-apps/api/menu', () => ({
    Menu: { default: async () => menu }, MenuItem: { new: create }, Submenu, PredefinedMenuItem,
  }));
  const guard = vi.fn((_proceed: () => void) => true);
  const detach = registerSplitterCloseGuard(guard);
  try {
    backend.invoke.mockResolvedValueOnce(snapshot({})).mockResolvedValue({ action: 'tray', trayAvailable: true });
    await initializeUiSettings();
    await vi.waitFor(() => expect(setAsAppMenu).toHaveBeenCalled());
    const error = new Error('menu unavailable');
    (failure === 'create' ? create : insert).mockRejectedValueOnce(error);
    registerMacSettings('First', vi.fn());
    await vi.waitFor(() => expect(warning).toHaveBeenCalledWith('Could not insert macOS Settings item', error));
    insert.mockClear();
    const open = vi.fn();
    const unregister = registerMacSettings('Settings', open);
    await vi.waitFor(() => expect(insert).toHaveBeenNthCalledWith(2, { item: 'Separator' }, 1));
    expect(insert).toHaveBeenNthCalledWith(1, expect.objectContaining({ text: 'Settings…', accelerator: 'Cmd+,' }), 1);
    insert.mock.calls[0][0].action({ id: 'settings' });
    expect(open).toHaveBeenCalledWith();
    unregister();
    const translated = vi.fn();
    const cleanup = registerMacSettings('Einstellungen', translated);
    await vi.waitFor(() => expect(setText).toHaveBeenCalledWith('Einstellungen…'));
    expect(insert).toHaveBeenCalledTimes(2);
    insert.mock.calls[0][0].action();
    expect(translated).toHaveBeenCalledWith();
    cleanup();
    expect(remove).toHaveBeenCalledWith(original);
    const quit = append.mock.calls[0][0];
    expect(quit).toMatchObject({ text: 'Quit Catalog', accelerator: 'Cmd+Q' });
    quit.action();
    expect(destroy).not.toHaveBeenCalled();
    guard.mock.calls[0][0]();
    await vi.waitFor(() => expect(destroy).toHaveBeenCalledOnce());
    expect(backend.invoke).toHaveBeenCalledWith('save_main_window_state', undefined);
    const save = backend.invoke.mock.calls.findIndex(([command]) => command === 'save_main_window_state');
    expect(backend.invoke.mock.invocationCallOrder[save]).toBeLessThan(destroy.mock.invocationCallOrder[0]);
  } finally {
    warning.mockRestore();
    detach();
    vi.doUnmock('@tauri-apps/api/menu');
    vi.doUnmock('@tauri-apps/api/window');
  }
});
