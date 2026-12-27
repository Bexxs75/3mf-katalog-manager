import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const bus = vi.hoisted(() => ({ handlers: new Map<string, Set<(event: { payload: unknown }) => void>>(), emitted: [] as [string, unknown][] }));
const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: native.invoke }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ onCloseRequested: async () => () => {} }) }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    const set = bus.handlers.get(name) ?? new Set();
    bus.handlers.set(name, set); set.add(handler);
    return () => set.delete(handler);
  }),
  emit: vi.fn(async (name: string, payload?: unknown) => { bus.emitted.push([name, payload]); }),
}));

// The announcement loads the event module lazily, so it needs a few turns of the event loop.
const settle = () => new Promise(resolve => setTimeout(resolve, 50));
const fire = (payload: unknown) => { for (const handler of [...(bus.handlers.get('settings-changed') ?? [])]) handler({ payload }); };
const changes = () => bus.emitted.filter(([name]) => name === 'settings-changed').map(([, payload]) => payload);

beforeEach(() => {
  vi.resetModules();
  bus.handlers.clear(); bus.emitted.length = 0; localStorage.clear();
  native.invoke.mockReset().mockImplementation(async (command: string) => command === 'get_ui_settings' ? { schema_version: 1, migrated_from_webview: true, values: {} } : undefined);
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
});
afterEach(async () => {
  // Write out the debounced setting now; its timer would otherwise fire after the test environment is gone.
  await (await import('./uiSettings')).flushUiSettings();
  delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__; window.history.replaceState(null, '', '/');
});

describe('preferences between the two windows', () => {
  it('the main window announces nothing until a settings window exists, then every change', async () => {
    const ui = await import('./uiSettings');
    await ui.initializeUiSettings();
    ui.uiSettings.setItem('3mf-katalog-theme', 'dark');
    await settle();
    expect(changes()).toEqual([]);
    ui.expectSettingsPeer();
    ui.uiSettings.setItem('3mf-katalog-theme', 'slate');
    ui.uiSettings.removeItem('3mf-katalog-theme');
    await settle();
    expect(changes()).toEqual([
      { source: 'main', kind: 'ui', key: '3mf-katalog-theme', value: 'slate', rev: 2 },
      { source: 'main', kind: 'ui', key: '3mf-katalog-theme', value: null, rev: 3 },
    ]);
  });

  it('the settings window always announces, and does not announce a value that did not change', async () => {
    window.history.replaceState(null, '', '/?window=settings');
    const ui = await import('./uiSettings');
    await ui.initializeUiSettings();
    ui.uiSettings.setItem('k', 'a');
    ui.uiSettings.setItem('k', 'a');
    await settle();
    expect(changes()).toEqual([{ source: 'settings', kind: 'ui', key: 'k', value: 'a', rev: 1 }]);
  });

  it('adopts what the other window changed without writing or announcing it again, and ignores its own echo', async () => {
    const ui = await import('./uiSettings');
    await ui.initializeUiSettings();
    await settle();
    const seen = vi.fn();
    const stop = ui.subscribeUiSettings(seen);
    fire({ source: 'settings', kind: 'ui', key: 'k', value: 'from-settings' });
    expect(ui.uiSettings.getItem('k')).toBe('from-settings');
    expect(seen).toHaveBeenCalled();
    fire({ source: 'main', kind: 'ui', key: 'k', value: 'own-echo' });
    fire({ source: 'settings', kind: 'backend', command: 'set_auto_tagging' });
    fire('garbage');
    expect(ui.uiSettings.getItem('k')).toBe('from-settings');
    await ui.flushUiSettings();
    expect(native.invoke.mock.calls.filter(([name]) => name === 'set_ui_setting')).toEqual([]);
    expect(changes()).toEqual([]);
    fire({ source: 'settings', kind: 'ui', key: 'k', value: null });
    expect(ui.uiSettings.getItem('k')).toBeNull();
    stop();
  });
});

describe('backend settings between the two windows', () => {
  it('a successful settings write is announced, a failed one and an ordinary command are not', async () => {
    const { invoke } = await import('./transport');
    native.invoke.mockImplementation(async (command: string) => { if (command === 'set_auto_tagging') return; if (command === 'set_thingiverse_enabled') throw new Error('x'); return []; });
    await invoke('set_auto_tagging', { enabled: true });
    await expect(invoke('set_thingiverse_enabled', { enabled: true })).rejects.toThrow('x');
    await invoke('list_file_summaries');
    await settle();
    expect(changes()).toEqual([{ source: 'main', kind: 'backend', command: 'set_auto_tagging' }]);
    // The command reaches the backend exactly as called.
    expect(native.invoke).toHaveBeenCalledWith('list_file_summaries');
  });
});
