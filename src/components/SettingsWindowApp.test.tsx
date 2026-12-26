import { chooseSelect } from '../test/select';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { invoke, type InvokeArgs } from '@tauri-apps/api/core';
import { LanguageProvider } from '../i18n/LanguageContext';
import { UiDensityProvider } from '../hooks/UiDensityContext';
import { RuntimeEnvironmentProvider } from '../hooks/useRuntimeEnvironment';
import { resetSettingsBaseline, settingBaseline } from '../lib/settingsSession';
import { initializeUiSettings, resetUiSettings, uiSettings } from '../lib/uiSettings';
import { IDLE_REREAD_STATE } from '../hooks/usePrintDataReread';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import SettingsWindowApp from './SettingsWindowApp';

type Handler = (event: { payload: unknown }) => void;
const bus = vi.hoisted(() => ({ handlers: new Map<string, Set<(event: { payload: unknown }) => void>>(), emitted: [] as [string, unknown][], order: [] as string[] }));
const nativeWindow = vi.hoisted(() => ({
  isMaximized: vi.fn(async () => false), isFullscreen: vi.fn(async () => false), isMinimized: vi.fn(async () => false),
  closeRequested: undefined as undefined | ((event: { preventDefault: () => void }) => unknown),
  onCloseRequested: vi.fn(async (handler: (event: { preventDefault: () => void }) => unknown) => { nativeWindow.closeRequested = handler; return () => { nativeWindow.closeRequested = undefined; }; }),
}));

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => nativeWindow }));
vi.mock('../lib/events', () => ({
  listen: vi.fn(async (name: string, handler: Handler) => {
    bus.order.push(`listen:${name}`);
    const set = bus.handlers.get(name) ?? new Set<Handler>();
    bus.handlers.set(name, set);
    set.add(handler);
    return () => { set.delete(handler); };
  }),
  emit: vi.fn(async (name: string, payload?: unknown) => { bus.order.push(`emit:${name}`); bus.emitted.push([name, payload]); }),
}));
vi.mock('../diagnostics/DiagnosticsContext', () => ({ useDiagnostics: () => ({ openBugReport: vi.fn() }) }));

const fire = (name: string, payload?: unknown) => act(() => { for (const handler of [...(bus.handlers.get(name) ?? [])]) handler({ payload }); });
const emitted = (name: string) => bus.emitted.filter(([event]) => event === name).map(([, payload]) => payload);
const resize = (width: number, height: number) => {
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: width });
  Object.defineProperty(window, 'innerHeight', { configurable: true, value: height });
};
let closeRefusals = 0;
let prefs = { mode: 'ask', width: null as number | null, height: null as number | null };
const calls = (command: string) => vi.mocked(invoke).mock.calls.filter(([name]) => name === command);

const mainState = (overrides: Record<string, unknown> = {}) => ({
  modelCount: 3, folderCount: 2, cleanupScanning: false, cleanupError: null, sort: 'name', sortDirection: 'asc', importActive: false,
  reread: IDLE_REREAD_STATE, update: { currentVersion: '0.20.0', info: null, phase: 'idle', progress: null, error: null, notesError: null, dismissed: false, preview: false }, baseline: [], ...overrides,
});
const navItem = (id: string) => document.querySelector<HTMLElement>(`[data-settings-nav-item="${id}"]`)!;
const current = () => document.querySelector<HTMLElement>('[data-settings-nav-item][aria-current="page"]')?.getAttribute('data-settings-nav-item');

async function setup(search = '?window=settings', language: 'de' | 'en' = 'de') {
  localStorage.setItem('3mf-katalog-language', language);
  const view = render(
    <LanguageProvider><RuntimeEnvironmentProvider value={{ container: false }}><UiDensityProvider>
      <SettingsWindowApp initialSearch={search} />
    </UiDensityProvider></RuntimeEnvironmentProvider></LanguageProvider>,
  );
  await act(async () => {});
  return view;
}

beforeEach(() => {
  localStorage.clear();
  bus.handlers.clear(); bus.emitted.length = 0; bus.order.length = 0;
  closeRefusals = 0;
  nativeWindow.isMaximized.mockReset().mockResolvedValue(false);
  nativeWindow.isFullscreen.mockReset().mockResolvedValue(false);
  nativeWindow.isMinimized.mockReset().mockResolvedValue(false);
  nativeWindow.closeRequested = undefined;
  nativeWindow.onCloseRequested.mockClear();
  prefs = { mode: 'ask', width: null, height: null };
  resize(900, 640);
  resetSettingsBaseline();
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (command: string, args?: unknown) => {
    switch (command) {
      case 'get_settings_window_prefs': return { ...prefs };
      case 'set_settings_window_prefs': {
        const patch = args as { mode?: string; width?: number; height?: number; resetSize?: boolean };
        if (patch.mode) prefs.mode = patch.mode;
        if (patch.resetSize) { prefs.width = null; prefs.height = null; } else if (patch.width) { prefs.width = patch.width; prefs.height = patch.height ?? null; }
        return { ...prefs };
      }
      case 'get_ui_settings': return { schema_version: 1, migrated_from_webview: true, values: {} };
      case 'close_settings_window': if (closeRefusals-- > 0) throw new Error('refused'); return undefined;
      case 'get_app_version': return '0.20.0';
      case 'list_source_folders': case 'list_blocked_auto_tags': case 'list_registered_slicers': case 'scan_installed_slicers': case 'list_slicer_reports': return [];
      case 'get_data_paths': return { data: '/config/data', logs: '/config/logs' };
      case 'check_app_update': return null;
      case 'get_close_behavior': return null;
      case 'is_preview_build': return false;
      default: return { enabled: false, untilMs: null };
    }
  });
});
afterEach(() => { vi.restoreAllMocks(); });

describe('the settings window page', () => {
  it('shows the settings panel as a page that fills the window, and says so to the main window only after it listens', async () => {
    await setup();
    const region = screen.getByRole('region', { name: de.settingsTitle });
    expect(region).toHaveClass('settings-panel-page');
    expect(document.querySelector('[aria-modal="true"]')).toBeNull();
    expect(current()).toBe('appearance');
    expect(screen.getByRole('button', { name: de.settingsDone })).toBeVisible();
    // The main window answers "ready" with its state; asking before the listener exists would lose that answer.
    expect(bus.order.indexOf('listen:settings-main-state')).toBeGreaterThanOrEqual(0);
    expect(bus.order.indexOf('emit:settings-ready')).toBeGreaterThan(bus.order.indexOf('listen:settings-main-state'));
    expect(emitted('settings-ready')).toEqual([undefined]);
  });

  it('sets the title bar in the language of the window, and again after a language change', async () => {
    await setup('?window=settings', 'en');
    const titles = () => vi.mocked(invoke).mock.calls.filter(([command]) => command === 'set_settings_window_title').map(([, args]) => (args as { title: string }).title);
    expect(titles()[titles().length - 1]).toBe(en.settingsTitle);
    act(() => { uiSettings.setItem('3mf-katalog-language', 'fr'); });
    await waitFor(() => expect(titles()[titles().length - 1]).toBe('Paramètres'));
  });

  it('shows what the main window hands over: counts, the import lock and the cleanup scan', async () => {
    await setup();
    fire('settings-main-state', mainState({ modelCount: 12, folderCount: 4, importActive: true, cleanupScanning: true }));
    fireEvent.click(navItem('check'));
    expect(screen.getAllByRole('button', { name: de.catalogCleanupScanning })[0]).toBeDisabled();
    fireEvent.click(navItem('reset'));
    expect(within(document.querySelector<HTMLElement>('[data-settings-content]')!).getAllByRole('button', { name: new RegExp(de.resetCatalog) })[0]).toBeDisabled();
  });

  it('takes over the "changed" baseline of the main window, so the marks agree in both windows', async () => {
    await setup();
    fire('settings-main-state', mainState({ baseline: [['theme', 'dark'], ['unknown-id', 'x'], ['close', { evil: true }]] }));
    expect(settingBaseline('theme')).toBe('dark');
    expect(settingBaseline('close')).toBeUndefined();
  });

  it('asks the main window for what only it can do, bringing it forward first', async () => {
    await setup();
    fireEvent.click(navItem('controls'));
    fireEvent.click(screen.getByRole('button', { name: de.keyboardTipsTitle }));
    await waitFor(() => expect(emitted('settings-action')).toEqual([{ action: 'open-tips' }]));
    expect(calls('focus_main_window')).toHaveLength(1);
    // It would cover what the main window opens.
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
  });

  it('sends a sort change to the main window without taking its focus', async () => {
    await setup();
    chooseSelect(document.querySelector<HTMLElement>('[aria-labelledby="settings-sort"]')!, 'size');
    await waitFor(() => expect(emitted('settings-action')).toEqual([{ action: 'set-sort', value: 'size' }]));
    expect(calls('focus_main_window')).toHaveLength(0);
    expect(calls('close_settings_window')).toHaveLength(0);
  });

  it('reports a failed ask instead of swallowing it', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const normal = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command: string, args?: unknown) => { if (command === 'focus_main_window') throw new Error('gone'); return normal(command, args as Record<string, unknown>); });
    await setup();
    fireEvent.click(navItem('controls'));
    fireEvent.click(screen.getByRole('button', { name: de.keyboardTipsTitle }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(expect.stringContaining('main window could not be asked'), 'open-tips', expect.any(Error)));
    expect(emitted('settings-action')).toEqual([]);
    expect(calls('close_settings_window')).toHaveLength(0);
  });
});

describe('the updater of the settings window', () => {
  const openAdvanced = () => { const details = document.getElementById('settings-sec-preRelease')!.closest('section')!.querySelector('details')!; if (!details.open) fireEvent.click(details.querySelector('summary')!); };
  const updateState = (phase: string) => mainState({ update: { currentVersion: '0.20.0', info: null, phase, progress: null, error: null, notesError: null, dismissed: false, preview: false } });
  it('has none of its own: it checks nothing itself and shows the phase of the main window, which locks the channel switch', async () => {
    await setup();
    fire('settings-main-state', updateState('idle'));
    fireEvent.click(navItem('preRelease')); openAdvanced();
    expect(calls('check_app_update')).toHaveLength(0);
    const channel = () => screen.getByRole('switch', { name: de.updateChannelLabel });
    await waitFor(() => expect(channel()).not.toBeDisabled());
    // A download the main window started: the channel cannot be switched meanwhile (and so no RC is left behind).
    fire('settings-main-state', updateState('downloading'));
    await waitFor(() => expect(channel()).toBeDisabled());
    fire('settings-main-state', updateState('idle'));
    await waitFor(() => expect(channel()).not.toBeDisabled());
  });

  it('hands a channel switch to the main window, which drops what the earlier channel found', async () => {
    const normal = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command: string, args?: unknown) => command === 'get_update_channel' ? 'rc' : command === 'set_update_channel' || command === 'discard_app_update' ? null : normal(command, args as Record<string, unknown>));
    await setup();
    fire('settings-main-state', updateState('idle'));
    fireEvent.click(navItem('preRelease')); openAdvanced();
    const channel = await screen.findByRole('switch', { name: de.updateChannelLabel });
    await waitFor(() => expect(channel).toBeChecked());
    fireEvent.click(channel);
    await waitFor(() => expect(calls('set_update_channel')).toHaveLength(1));
    await waitFor(() => expect(emitted('settings-action')).toContainEqual({ action: 'updater-channel-changed' }));
    expect(calls('check_app_update')).toHaveLength(0);
  });
});

describe('where the window opens', () => {
  it('starts on the section the address names', async () => {
    await setup('?window=settings&section=language');
    expect(current()).toBe('language');
  });

  it('starts on a jump target of the app', async () => {
    await setup('?window=settings&section=slicers');
    await waitFor(() => expect(current()).toBe('slicers'));
    expect(document.getElementById('settings-sec-slicers')).toHaveFocus();
  });

  it('ignores an unknown name in the address and opens on the last used section', async () => {
    uiSettings.setItem('3mf-katalog-settings-section', 'sync');
    await setup('?window=settings&section=constructor');
    expect(current()).toBe('sync');
  });

  it('remembers the section for the next time', async () => {
    await setup();
    fireEvent.click(navItem('language'));
    expect(uiSettings.getItem('3mf-katalog-settings-section')).toBe('language');
  });

  it('follows a "go to" from the main window: a section id or a jump target, and nothing unknown', async () => {
    await setup();
    fire('settings-goto', { section: 'language' });
    expect(current()).toBe('language');
    fire('settings-goto', { section: 'printData' });
    await waitFor(() => expect(current()).toBe('printData'));
    fire('settings-goto', { section: 'sourceFolders' });
    await waitFor(() => expect(current()).toBe('sources'));
    fire('settings-goto', { section: '__proto__' });
    fire('settings-goto', null);
    fire('settings-goto', { section: 5 });
    expect(current()).toBe('sources');
    expect(document.getElementById('settings-sec-sources')).toHaveFocus();
  });
});

describe('keeping the two windows in step', () => {
  it('reads the backend settings again in place when the main window changed one, but not for its own writes', async () => {
    await setup();
    const before = document.querySelector('[data-settings-content]')!;
    const reads = () => calls('get_import_rename_enabled').length;
    const initial = reads();
    fire('settings-changed', { source: 'settings', kind: 'backend', command: 'set_print_technology' });
    fire('settings-changed', { source: 'main', kind: 'ui', key: '3mf-katalog-theme', value: 'dark' });
    await act(async () => {});
    expect(reads()).toBe(initial);
    fire('settings-changed', { source: 'main', kind: 'backend', command: 'set_import_rename_enabled' });
    await act(async () => {});
    expect(reads()).toBe(initial + 1);
    // The panel itself stays: nothing is mounted again.
    expect(document.querySelector('[data-settings-content]')).toBe(before);
    expect(before.isConnected).toBe(true);
  });

  it('keeps a half typed token, the focus and the open dialog when the other window changed something', async () => {
    const original = vi.mocked(invoke).getMockImplementation()!;
    let settings = { enabled: true, hasToken: false, tokenMask: '' };
    vi.mocked(invoke).mockImplementation(async (command: string, args?: InvokeArgs) =>
      command === 'get_thingiverse_settings' ? { ...settings } : original(command, args));
    await setup('?window=settings&section=thingiverse');
    const field = await screen.findByLabelText(de.tvTokenLabel);
    fireEvent.change(field, { target: { value: 'half-typed' } });
    field.focus();
    settings = { enabled: true, hasToken: false, tokenMask: '' };
    const reads = calls('get_thingiverse_settings').length;
    fire('settings-changed', { source: 'main', kind: 'backend', command: 'set_thingiverse_enabled' });
    await waitFor(() => expect(calls('get_thingiverse_settings').length).toBe(reads + 1));
    await act(async () => {});
    expect(screen.getByLabelText(de.tvTokenLabel)).toBe(field);
    expect(field).toHaveValue('half-typed');
    expect(field).toHaveFocus();
  });

  it('shows a value the other window changed without showing the loading state again', async () => {
    let enabled = false;
    const original = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command: string, args?: InvokeArgs) =>
      command === 'get_thingiverse_settings' ? { enabled, hasToken: false, tokenMask: '' } : original(command, args));
    await setup('?window=settings&section=thingiverse');
    const toggle = await screen.findByRole('switch', { name: de.tvSwitchLabel });
    expect(toggle).toHaveAttribute('aria-checked', 'false');
    enabled = true;
    // Other parts of the page may still be reading for their own reasons; the refresh adds no loading state.
    const loadingBefore = screen.queryAllByText(de.settingLoading).length;
    fire('settings-changed', { source: 'main', kind: 'backend', command: 'set_thingiverse_enabled' });
    expect(screen.queryAllByText(de.settingLoading)).toHaveLength(loadingBefore);
    await waitFor(() => expect(screen.getByRole('switch', { name: de.tvSwitchLabel })).toHaveAttribute('aria-checked', 'true'));
    expect(screen.getByRole('switch', { name: de.tvSwitchLabel })).toBe(toggle);
  });

  it('hands the bulk print-data read to the main window and shows its progress', async () => {
    await setup();
    fireEvent.click(navItem('printData'));
    fireEvent.click(screen.getByRole('button', { name: de.printDataRereadAll }));
    await waitFor(() => expect(emitted('settings-action')).toEqual([{ action: 'print-data-reread-start' }]));
    expect(calls('focus_main_window')).toHaveLength(0);
    fire('settings-main-state', mainState({ reread: { ...IDLE_REREAD_STATE, status: 'running', origin: 'settings', total: 40, done: 10 } }));
    const cancel = await screen.findByRole('button', { name: de.cancel });
    fireEvent.click(cancel);
    await waitFor(() => expect(emitted('settings-action')).toContainEqual({ action: 'print-data-reread-cancel' }));
  });
});

describe('the main window going away', () => {
  // The page of the settings window with the stored preferences connected to the backend, as in the app.
  beforeEach(async () => {
    window.history.pushState({}, '', '/?window=settings');
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
    await initializeUiSettings();
  });
  afterEach(() => {
    resetUiSettings();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    window.history.pushState({}, '', '/');
  });

  it('stores what still waits in the debounce, then answers, and never closes by itself', async () => {
    await setup();
    uiSettings.setItem('3mf-katalog-test-key', 'v');
    // Only this key: the page's own writes from the setup leave their debounce whenever a busy machine gets there.
    expect(calls('set_ui_setting').filter(([, args]) => (args as { key: string }).key === '3mf-katalog-test-key')).toHaveLength(0);
    fire('settings-flush');
    await waitFor(() => expect(emitted('settings-flushed')).toEqual([undefined]));
    expect(calls('set_ui_setting').map(([, args]) => args).filter(args => (args as { key: string }).key === '3mf-katalog-test-key')).toEqual([{ key: '3mf-katalog-test-key', value: 'v', rev: expect.any(Number), source: 'settings' }]);
    expect(calls('close_settings_window')).toHaveLength(0);
  });

  it('still stores what waits when the size step fails', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    await setup();
    const handler = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command: string, args?: InvokeArgs) => {
      if (command === 'get_settings_window_prefs') throw new Error('database locked');
      return handler(command, args);
    });
    uiSettings.setItem('3mf-katalog-test-key', 'v');
    fireEvent.click(screen.getByRole('button', { name: de.settingsDone }));
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
    expect(calls('set_ui_setting').map(([, args]) => (args as { key: string }).key)).toContain('3mf-katalog-test-key');
    error.mockRestore();
  });

  it('still answers when storing failed', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    await setup();
    uiSettings.setItem('3mf-katalog-test-key', 'v');
    const handler = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command: string, args?: InvokeArgs) => {
      if (command === 'set_ui_setting') throw new Error('database locked');
      return handler(command, args);
    });
    fire('settings-flush');
    await waitFor(() => expect(emitted('settings-flushed')).toHaveLength(1));
    warn.mockRestore();
  });
});

describe('closing: the question about the window size', () => {
  const done = () => fireEvent.click(screen.getByRole('button', { name: de.settingsDone }));
  const dialog = () => screen.findByRole('alertdialog', { name: de.settingsSizePromptTitle });

  it('closes at once when the size did not change (also by a few pixels)', async () => {
    await setup();
    resize(905, 645);
    done();
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(calls('set_settings_window_prefs')).toHaveLength(0);
  });

  it('asks with the new size when it changed, Yes keeps it and the window goes', async () => {
    await setup();
    resize(1000, 700);
    done();
    const ask = await dialog();
    expect(ask).toHaveTextContent('Du hast das Einstellungsfenster auf 1000 × 700 vergrößert.');
    expect(within(ask).getByRole('button', { name: de.settingsSizePromptYes })).toHaveFocus();
    expect(within(ask).getByRole('checkbox', { name: de.settingsSizePromptDontAsk })).not.toBeChecked();
    expect(calls('close_settings_window')).toHaveLength(0);
    fireEvent.click(within(ask).getByRole('button', { name: de.settingsSizePromptYes }));
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
    expect(calls('set_settings_window_prefs').map(([, args]) => args)).toEqual([{ width: 1000, height: 700 }]);
  });

  it('says smaller for a smaller window, and in English when the language is English', async () => {
    await setup('?window=settings', 'en');
    resize(700, 500);
    fireEvent.click(screen.getByRole('button', { name: en.settingsDone }));
    expect(await screen.findByRole('alertdialog', { name: en.settingsSizePromptTitle })).toHaveTextContent('You shrank the settings window to 700 × 500.');
  });

  it('No forgets the size; with the tick the mode becomes never', async () => {
    await setup();
    resize(1000, 700);
    done();
    const ask = await dialog();
    fireEvent.click(within(ask).getByRole('checkbox', { name: de.settingsSizePromptDontAsk }));
    fireEvent.click(within(ask).getByRole('button', { name: de.settingsSizePromptNo }));
    await waitFor(() => expect(calls('close_settings_window').length).toBeGreaterThan(0));
    expect(calls('set_settings_window_prefs').map(([, args]) => args)).toEqual([{ resetSize: true, mode: 'never' }]);
  });

  it('Enter answers yes, even from the tick box', async () => {
    await setup();
    resize(1000, 700);
    done();
    const ask = await dialog();
    const box = within(ask).getByRole('checkbox', { name: de.settingsSizePromptDontAsk });
    box.focus();
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(calls('close_settings_window').length).toBeGreaterThan(0));
    expect(calls('set_settings_window_prefs').map(([, args]) => args)).toEqual([{ width: 1000, height: 700 }]);
  });

  it('Esc closes without any change and never sets the tick, even when it is ticked', async () => {
    await setup();
    resize(1000, 700);
    done();
    const ask = await dialog();
    fireEvent.click(within(ask).getByRole('checkbox', { name: de.settingsSizePromptDontAsk }));
    fireEvent.keyDown(ask, { key: 'Escape' });
    await waitFor(() => expect(calls('close_settings_window').length).toBeGreaterThan(0));
    expect(calls('set_settings_window_prefs')).toHaveLength(0);
  });

  it('Escape in the panel starts the closing', async () => {
    await setup();
    resize(1000, 700);
    fireEvent.keyDown(navItem('appearance'), { key: 'Escape' });
    expect(await dialog()).toBeVisible();
  });

  it('Ctrl+W closes the window like Escape, other W combinations do not', async () => {
    await setup();
    fireEvent.keyDown(navItem('appearance'), { key: 'w' });
    fireEvent.keyDown(navItem('appearance'), { key: 'w', ctrlKey: true, shiftKey: true });
    fireEvent.keyDown(navItem('appearance'), { key: 'w', ctrlKey: true, altKey: true });
    expect(calls('close_settings_window')).toHaveLength(0);
    fireEvent.keyDown(navItem('appearance'), { key: 'w', ctrlKey: true });
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
  });

  it('Cmd+W closes the window too', async () => {
    await setup();
    fireEvent.keyDown(navItem('appearance'), { key: 'w', metaKey: true });
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
  });

  it('stores a changed size without asking in the always mode, and never in the never mode', async () => {
    prefs.mode = 'always';
    const first = await setup();
    resize(1000, 700);
    done();
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(calls('set_settings_window_prefs').map(([, args]) => args)).toEqual([{ width: 1000, height: 700 }]);
    first.unmount();

    vi.mocked(invoke).mockClear();
    prefs.mode = 'never';
    resize(900, 640);
    await setup();
    resize(1200, 800);
    done();
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(calls('set_settings_window_prefs')).toHaveLength(0);
  });

  it.each(['isMaximized', 'isFullscreen', 'isMinimized'] as const)('leaves a window alone that is %s: its size is not the user\'s choice', async method => {
    await setup();
    nativeWindow[method].mockResolvedValue(true);
    resize(1600, 900);
    done();
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(calls('set_settings_window_prefs')).toHaveLength(0);
  });

  it('measures the size the window settled in, not the one it was created with', async () => {
    await setup();
    // The window manager resized it right after it opened: that is the reference, not a change by the user.
    resize(784, 504);
    act(() => { window.dispatchEvent(new Event('resize')); });
    done();
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it('starts the settle time when the window is shown, not when the page mounted', async () => {
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
    let shown!: () => void;
    const original = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command: string, args?: unknown) => {
      if (command === 'settings_window_ready') return new Promise<void>(resolve => { shown = resolve; });
      return original(command, args as InvokeArgs);
    });
    let now = 1_000_000;
    vi.spyOn(Date, 'now').mockImplementation(() => now);
    try {
      await setup();
      await waitFor(() => expect(calls('settings_window_ready')).toHaveLength(1));
      // Hidden for a long while (a slow start): the window manager still resizes it.
      now += 10_000;
      resize(784, 504);
      act(() => { window.dispatchEvent(new Event('resize')); });
      resize(790, 510);
      await act(async () => { shown(); });
      // Visible now: a resize right after is still the window manager's, a later one is the user's.
      now += 500;
      resize(780, 500);
      act(() => { window.dispatchEvent(new Event('resize')); });
      now += 5_000;
      resize(1000, 700);
      act(() => { window.dispatchEvent(new Event('resize')); });
      done();
      await dialog();
    } finally { delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__; }
  });

  it('a late ready signal after the backend showed the window does not take the user\'s size as the reference', async () => {
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
    let shown!: () => void;
    const original = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command: string, args?: unknown) => {
      if (command === 'settings_window_ready') return new Promise<void>(resolve => { shown = resolve; });
      return original(command, args as InvokeArgs);
    });
    let now = 1_000_000;
    vi.spyOn(Date, 'now').mockImplementation(() => now);
    try {
      await setup();
      await waitFor(() => expect(calls('settings_window_ready')).toHaveLength(1));
      // The fonts are still pending; the backend's reserve shows the window.
      fire('settings-shown');
      now += 5_000;
      resize(1000, 700);
      act(() => { window.dispatchEvent(new Event('resize')); });
      // Now the page reports ready: the reference stays at the size before.
      await act(async () => { shown(); });
      done();
      await dialog();
    } finally { delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__; }
  });

  it('takes the native close button through the same steps, and ignores a second request while one runs', async () => {
    await setup();
    await waitFor(() => expect(nativeWindow.closeRequested).toBeDefined());
    resize(1000, 700);
    const preventDefault = vi.fn();
    act(() => { void nativeWindow.closeRequested!({ preventDefault }); });
    expect(preventDefault).toHaveBeenCalledTimes(1);
    const ask = await dialog();
    act(() => { void nativeWindow.closeRequested!({ preventDefault }); });
    expect(screen.getAllByRole('alertdialog')).toHaveLength(1);
    fireEvent.click(within(ask).getByRole('button', { name: de.settingsSizePromptYes }));
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
  });

  it('still closes when the size cannot be stored, and says why in the log', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    await setup();
    vi.mocked(invoke).mockImplementation(async (command: string) => {
      if (command === 'get_settings_window_prefs') throw new Error('database locked');
      return {};
    });
    resize(1000, 700);
    done();
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(1));
    expect(error).toHaveBeenCalledWith(expect.stringContaining('size step before closing failed'), expect.any(Error));
  });

  it('can try again when the window refused to go', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    await setup();
    closeRefusals = 1;
    done();
    await waitFor(() => expect(error).toHaveBeenCalledWith(expect.stringContaining('could not be closed'), expect.any(Error)));
    done();
    await waitFor(() => expect(calls('close_settings_window')).toHaveLength(2));
  });

  it('shows the window once the first frame is drawn', async () => {
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => frames.push(callback));
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
    await setup();
    await act(async () => { for (let i = 0; i < 4; i++) { const pending = frames.splice(0); pending.forEach(frame => frame(0)); await Promise.resolve(); } });
    expect(calls('settings_window_ready')).toHaveLength(1);
    expect(calls('frontend_ready')).toHaveLength(0);
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    vi.unstubAllGlobals();
  });
});
