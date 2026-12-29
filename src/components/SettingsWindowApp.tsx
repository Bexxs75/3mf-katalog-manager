import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { emit, listen } from '../lib/events';
import { invoke } from '../lib/transport';
import { flushUiSettings, subscribeUiSettings, uiSettings } from '../lib/uiSettings';
import { importSettingsBaseline } from '../lib/settingsSession';
import { loadView, saveView } from '../lib/viewPreference';
import { loadBundleCollapse, saveBundleCollapse } from '../lib/bundleCollapsePreference';
import { loadIncludeSubfolders, saveIncludeSubfolders } from '../lib/subfolderPreference';
import { SETTINGS_EVENTS, type SettingsAction, type SettingsGoto, type UpdaterAction, type SettingsMainState } from '../lib/settingsEvents';
import { resolveSettingsGoto, type SettingsRequest, type SettingsSectionId } from '../lib/settingsNav';
import { closeSettingsWindow, setSettingsWindowTitle, getSettingsWindowPrefs, setSettingsWindowPrefs } from '../lib/settingsWindow';
import { answerPrefs, decideSize, type SizeAnswer, type WindowSize } from '../lib/settingsWindowSize';
import { showAfterPaint } from '../lib/startup';
import { useT } from '../i18n/LanguageContext';
import { useTheme } from '../hooks/useTheme';
import { useUiDensity } from '../hooks/UiDensityContext';
import { useDetailPanel } from '../hooks/useDetailPanel';
import { useDisplayPreference } from '../hooks/useDisplayPreference';
import { useSingleKeyShortcuts } from '../hooks/useSingleKeyShortcuts';
import { useSlicers } from '../hooks/useSlicers';
import { useCatalogBaseDir } from '../hooks/useCatalogBaseDir';
import { useCatalogBackup } from '../hooks/useCatalogBackup';
import { IDLE_UPDATER_MIRROR, type UpdaterMirror, type UpdaterView } from '../hooks/useUpdater';
import { ImportLockContext } from '../hooks/ImportLockContext';
import { SettingsRefreshContext } from '../hooks/SettingsRefreshContext';
import { SlicerReportsContext, useSlicerReports } from '../hooks/SlicerReportsContext';
import { IDLE_REREAD_STATE, PrintDataRereadContext, type PrintDataRereadApi } from '../hooks/usePrintDataReread';
import { StorageSlowNotice } from './StorageSlowNotice';
import { SettingsPanel } from './SettingsPanel';
import { SizePromptDialog } from './SizePromptDialog';

const SECTION_KEY = '3mf-katalog-settings-section';
/** The window settles in its first moments (the window manager places and sizes it); a later change is the user's. */
const SETTLE_MS = 1500;

const NO_MAIN: SettingsMainState = {
  modelCount: 0, folderCount: 0, cleanupScanning: false, cleanupError: null, sort: 'name', sortDirection: 'asc',
  importActive: false, reread: IDLE_REREAD_STATE, update: IDLE_UPDATER_MIRROR, baseline: [],
};

const viewport = (): WindowSize => ({ width: Math.round(window.innerWidth), height: Math.round(window.innerHeight) });

/** Listens first, then says "ready", so the main window's answer cannot arrive before anyone is listening. */
function useMainState(): SettingsMainState {
  const [state, setState] = useState<SettingsMainState>(NO_MAIN);
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    Promise.resolve(listen<SettingsMainState>(SETTINGS_EVENTS.mainState, event => {
      const next = event.payload;
      if (!alive || typeof next !== 'object' || next === null) return;
      setState({ ...NO_MAIN, ...next });
      if (Array.isArray(next.baseline)) importSettingsBaseline(next.baseline);
    })).then(fn => {
      if (!alive) { fn?.(); return; }
      stop = fn;
      void emit(SETTINGS_EVENTS.ready).catch(error => console.warn('[settings] telling the main window about this window failed:', error));
    }).catch(error => console.warn('[settings] listening for the main window failed:', error));
    return () => { alive = false; stop?.(); };
  }, []);
  return state;
}

/**
 * Hands the main window an action; `focus` brings that window forward first (it opens a dialog or a view there).
 * False when it could not be asked.
 */
async function askMainWindow(request: SettingsAction, focus = true) {
  try {
    if (focus) await invoke('focus_main_window');
    await emit(SETTINGS_EVENTS.action, request);
    return true;
  } catch (error) {
    console.error('[settings] the main window could not be asked:', request.action, error);
    return false;
  }
}

/** Reading the bulk print-data job from the main window: its state comes over, start and cancel go back. */
function MirroredPrintDataReread({ state, children }: { state: SettingsMainState['reread']; children: ReactNode }) {
  const api = useMemo<PrintDataRereadApi>(() => ({
    state,
    start: () => { void askMainWindow({ action: 'print-data-reread-start' }, false); return 'started'; },
    cancel: () => { void askMainWindow({ action: 'print-data-reread-cancel' }, false); },
    dismiss: origin => { void askMainWindow({ action: 'print-data-reread-dismiss', value: origin }, false); },
  }), [state]);
  return <PrintDataRereadContext.Provider value={api}>{children}</PrintDataRereadContext.Provider>;
}

/** The updater of the main window, shown here: its state comes over, every action goes back (one controller, one download, one channel). */
function useMirroredUpdater(mirror: UpdaterMirror): UpdaterView {
  return useMemo<UpdaterView>(() => {
    const ask = (action: UpdaterAction) => () => { void askMainWindow({ action }, false); };
    return {
      ...mirror,
      checkNow: ask('updater-check'), startUpdate: ask('updater-start'), install: ask('updater-install'), retry: ask('updater-retry'),
      later: ask('updater-later'), dismiss: ask('updater-dismiss'), openNotes: ask('updater-notes'), channelChanged: ask('updater-channel-changed'),
    };
  }, [mirror]);
}

/** The slicer reports list lives here too, but its inbox dialog is the main window's. */
function ForwardedSlicerInbox({ onOpen, children }: { onOpen: () => void; children: ReactNode }) {
  const reports = useSlicerReports();
  const value = useMemo(() => ({ ...reports, openInbox: onOpen }), [reports, onOpen]);
  return <SlicerReportsContext.Provider value={value}>{children}</SlicerReportsContext.Provider>;
}

/**
 * The page of the settings window: the settings panel on its own, with the facts of the main window handed over.
 * Providers (language, environment, preferences) come from `main.tsx`.
 */
export default function SettingsWindowApp({ initialSearch = window.location.search }: { initialSearch?: string }) {
  const t = useT();
  const main = useMainState();
  const { setting: theme, setTheme } = useTheme();
  const { density, setDensity } = useUiDensity();
  const { defaultDetailPanel, setDefaultDetailPanel } = useDetailPanel();
  const { preference, setPreference } = useDisplayPreference();
  const [shortcuts, setShortcuts] = useSingleKeyShortcuts();
  const slicers = useSlicers();
  const { catalogBaseDir } = useCatalogBaseDir();
  const update = useMirroredUpdater(main.update);
  const backup = useCatalogBackup();
  const view = useSyncExternalStore(subscribeUiSettings, loadView);
  const collapseBundles = useSyncExternalStore(subscribeUiSettings, loadBundleCollapse);
  const includeSubfolders = useSyncExternalStore(subscribeUiSettings, loadIncludeSubfolders);

  // Which section opens: the one the address names (an explicit entry: on a narrow window it opens its content
  // at once), else the one used last (only remembered: the overview comes first there).
  const [entrySection] = useState<SettingsSectionId | null>(() => {
    const resolved = resolveSettingsGoto(new URLSearchParams(initialSearch).get('section'));
    return resolved?.kind === 'section' ? resolved.section : null;
  });
  const [section, setSection] = useState<SettingsSectionId | null>(() => {
    if (entrySection) return entrySection;
    const stored = resolveSettingsGoto(uiSettings.getItem(SECTION_KEY));
    return stored?.kind === 'section' ? stored.section : null;
  });
  const requestCount = useRef(0);
  const [request, setRequest] = useState<SettingsRequest | null>(() => {
    const resolved = resolveSettingsGoto(new URLSearchParams(initialSearch).get('section'));
    return resolved?.kind === 'target' ? { target: resolved.target, nonce: ++requestCount.current } : null;
  });
  const goTo = useCallback((name: unknown) => {
    const resolved = resolveSettingsGoto(name);
    if (resolved?.kind === 'target') setRequest({ target: resolved.target, nonce: ++requestCount.current });
    else if (resolved?.kind === 'section') { setSection(resolved.section); setRequest(null); }
  }, []);
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    Promise.resolve(listen<SettingsGoto>(SETTINGS_EVENTS.goto, event => goTo(event.payload?.section)))
      .then(fn => { if (alive) stop = fn; else fn?.(); })
      .catch(error => console.warn('[settings] listening for jumps failed:', error));
    return () => { alive = false; stop?.(); };
  }, [goTo]);
  const changeSection = useCallback((next: SettingsSectionId) => { setSection(next); uiSettings.setItem(SECTION_KEY, next); }, []);

  // The main window changed a setting that the backend keeps: the parts of the panel that load it read it again
  // in place (the panel itself stays: drafts, focus and open dialogs are kept).
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    Promise.resolve(listen(SETTINGS_EVENTS.changed, event => {
      const change = event.payload as { source?: string; kind?: string } | undefined;
      if (change?.source === 'main' && change.kind === 'backend') setRevision(n => n + 1);
    })).then(fn => { if (alive) stop = fn; else fn?.(); }).catch(() => {});
    return () => { alive = false; stop?.(); };
  }, []);

  // The main window is going away: store what still waits in the debounce, then say so (it destroys this window after that).
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    Promise.resolve(listen(SETTINGS_EVENTS.flush, () => {
      void flushUiSettings()
        .catch(error => console.warn('[settings] storing the changes before the main window closed failed:', error))
        .finally(() => { void emit(SETTINGS_EVENTS.flushed).catch(() => {}); });
    })).then(fn => { if (alive) stop = fn; else fn?.(); }).catch(error => console.warn('[settings] listening for the flush request failed:', error));
    return () => { alive = false; stop?.(); };
  }, []);

  // Closing: ask about a changed size first, store what was said, then the window goes.
  const [prompt, setPrompt] = useState<{ size: WindowSize; direction: 'larger' | 'smaller'; answer: (answer: SizeAnswer) => void } | null>(null);
  const reference = useRef(viewport());
  // The window manager may still resize a window that was created hidden: the reference follows every resize until the
  // window has been visible for SETTLE_MS (the timer starts when it is shown, not when the page mounted).
  const settleUntil = useRef(Number.POSITIVE_INFINITY);
  // Once only: whichever shows the window first (the page's ready signal or the backend's reserve) starts the settling;
  // a later one must not take a size the user may have set meanwhile as the reference.
  const markShown = useCallback(() => {
    if (Number.isFinite(settleUntil.current)) return;
    reference.current = viewport();
    settleUntil.current = Date.now() + SETTLE_MS;
  }, []);
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    Promise.resolve(listen(SETTINGS_EVENTS.shown, markShown))
      .then(fn => { if (alive) stop = fn; else fn?.(); })
      .catch(error => console.warn('[settings] listening for the shown event failed:', error));
    return () => { alive = false; stop?.(); };
  }, [markShown]);
  useEffect(() => {
    const follow = () => { if (Date.now() < settleUntil.current) reference.current = viewport(); };
    window.addEventListener('resize', follow);
    return () => window.removeEventListener('resize', follow);
  }, []);
  const closing = useRef(false);
  const closeWindow = useCallback(async () => {
    if (closing.current) return;
    closing.current = true;
    try {
      await applySizeRules(reference.current, size => new Promise<SizeAnswer>(resolve => {
        setPrompt({ size: size.size, direction: size.direction, answer: resolve });
      }));
    } catch (error) {
      console.error('[settings] the size step before closing failed; closing anyway:', error);
    }
    setPrompt(null);
    // Apart from the size step: a failure there must not lose what was changed in this window.
    try {
      await flushUiSettings();
    } catch (error) {
      console.error('[settings] saving before closing failed; closing anyway:', error);
    }
    try {
      // An app command, not a window call: the window may not destroy itself, the backend checks who asks.
      await closeSettingsWindow();
    } catch (error) {
      closing.current = false;
      console.error('[settings] the settings window could not be closed:', error);
    }
  }, []);
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    getCurrentWindow().onCloseRequested(event => { event.preventDefault(); void closeWindow(); })
      .then(fn => { if (alive) stop = fn; else fn(); })
      .catch(error => console.warn('[settings] listening for the close request failed:', error));
    return () => { alive = false; stop?.(); };
  }, [closeWindow]);

  // This window stays above the main window, so it closes (saving first) to show what opens there.
  const handOff = useCallback((request: SettingsAction) => {
    void askMainWindow(request).then(asked => { if (asked) void closeWindow(); });
  }, [closeWindow]);
  const openSlicerInbox = useCallback(() => handOff({ action: 'open-slicer-inbox' }), [handOff]);
  // Ctrl+W (Cmd+W on macOS) closes a window in most apps. The window has no menu bar that would carry the shortcut,
  // so it is handled here, through the same closing path as Escape and the Done button. An open dialog keeps the key
  // out, as it does for Escape. The main window has no such shortcut and is not touched.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.altKey || event.shiftKey) return;
      if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== 'w') return;
      if (document.querySelector('[role="dialog"], [role="alertdialog"]')) return;
      event.preventDefault();
      void closeWindow();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [closeWindow]);
  // The window was created hidden: show it once the first frame is painted.
  useEffect(() => showAfterPaint('settings_window_ready', markShown), [markShown]);
  // The title bar is the window's own, set when it was created: it follows a language change made in this window.
  useEffect(() => {
    document.title = t('settingsTitle');
    setSettingsWindowTitle(t('settingsTitle'))
      .catch(error => console.warn('[settings] setting the window title failed:', error));
  }, [t]);

  return (
    <ImportLockContext.Provider value={main.importActive}>
      <MirroredPrintDataReread state={main.reread}>
        <ForwardedSlicerInbox onOpen={openSlicerInbox}>
          <div className="h-screen bg-[var(--bg)] text-[var(--ink)] overflow-hidden" style={{ fontSize: 'var(--fs-body)' }}>
            <StorageSlowNotice />
            <SettingsRefreshContext.Provider value={revision}>
              <SettingsPanel
                overlay
                page
                onClose={() => void closeWindow()}
                onOpenPrinters={() => handOff({ action: 'open-printers' })}
                onOpenTips={() => handOff({ action: 'open-tips' })}
                onOpenWhatsNew={() => handOff({ action: 'open-whats-new' })}
                onCheckSourceFolders={() => handOff({ action: 'check-source-folders' })}
                request={request}
                section={section}
                entrySection={entrySection}
                onSectionChange={changeSection}
                view={view} onViewChange={saveView}
                sort={main.sort} onSortChange={value => void askMainWindow({ action: 'set-sort', value }, false)}
                sortDirection={main.sortDirection} onSortDirectionChange={value => void askMainWindow({ action: 'set-sort-direction', value }, false)}
                collapseBundles={collapseBundles} onCollapseBundlesChange={saveBundleCollapse}
                includeSubfolders={includeSubfolders} onIncludeSubfoldersChange={saveIncludeSubfolders}
                detailPanel={defaultDetailPanel} onDetailPanelChange={setDefaultDetailPanel}
                singleKeyShortcuts={shortcuts} onSingleKeyShortcutsChange={setShortcuts}
                themeSetting={theme} onThemeChange={setTheme}
                uiDensity={density} onUiDensityChange={setDensity}
                displayPreference={preference} onDisplayPreferenceChange={setPreference}
                slicers={slicers.slicers} primarySlicerId={slicers.primaryId}
                onAddSlicer={() => void slicers.addSlicer()} addSlicerError={slicers.addSlicerError}
                onRemoveSlicer={slicers.removeSlicer} onSetPrimarySlicer={slicers.setPrimary}
                onScanCatalogIssues={() => handOff({ action: 'scan-catalog-issues' })}
                cleanupScanning={main.cleanupScanning} cleanupError={main.cleanupError}
                onExportCatalog={backup.exportCatalog}
                // The backend already uses the new catalog: both windows load again.
                onImportCatalog={() => void backup.importCatalog(() => { void askMainWindow({ action: 'reload-main' }, false); window.location.reload(); })}
                catalogBackupError={backup.catalogBackupError} onClearCatalogBackupError={backup.clearCatalogBackupError}
                catalogModelCount={main.modelCount} catalogFolderCount={main.folderCount}
                onCatalogReset={() => handOff({ action: 'catalog-reset-done' })}
                catalogBaseDir={catalogBaseDir}
                onOpenCatalogSetup={() => handOff({ action: 'open-catalog-setup' })}
                update={update}
              />
            </SettingsRefreshContext.Provider>
          </div>
        </ForwardedSlicerInbox>
      </MirroredPrintDataReread>
      {prompt && <SizePromptDialog size={prompt.size} direction={prompt.direction} onAnswer={prompt.answer} />}
    </ImportLockContext.Provider>
  );
}

/**
 * Decides what closing does with the window size and carries it out. A maximized, fullscreen or minimized window is
 * left alone (its size is the screen's, not one the user chose); so is a size that cannot be measured.
 */
async function applySizeRules(reference: WindowSize, ask: (question: { size: WindowSize; direction: 'larger' | 'smaller' }) => Promise<SizeAnswer>) {
  const prefs = await getSettingsWindowPrefs();
  if (prefs.mode === 'never') return;
  const win = getCurrentWindow();
  const [maximized, fullscreen, minimized] = await Promise.all([win.isMaximized(), win.isFullscreen(), win.isMinimized()]);
  if (maximized || fullscreen || minimized) return;
  const current = viewport();
  if (current.width <= 0 || current.height <= 0) return;
  const decision = decideSize(prefs.mode, current, reference);
  if (decision.kind === 'none') return;
  if (decision.kind === 'save') {
    await setSettingsWindowPrefs({ width: decision.size.width, height: decision.size.height });
    return;
  }
  const answer = await ask(decision);
  const patch = answerPrefs(answer, decision.size);
  if (patch) await setSettingsWindowPrefs(patch);
}
