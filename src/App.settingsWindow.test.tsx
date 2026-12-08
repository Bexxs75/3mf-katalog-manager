import { currentVersion as bundledVersion } from './lib/releaseNotes';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import App from './App';
import { LanguageProviderWithDiagnostics } from './test/renderWithDiagnostics';
import { UiDensityProvider } from './hooks/UiDensityContext';
import { de } from './i18n/de';
import { makeModelFileSummary } from './test/factories';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), convertFileSrc: (path: string) => path }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn().mockResolvedValue(() => {}), emit: vi.fn().mockResolvedValue(undefined) }));
vi.mock('@tauri-apps/api/webview', () => ({ getCurrentWebview: () => ({ onDragDropEvent: vi.fn().mockResolvedValue(() => {}) }) }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));
vi.mock('./components/BackgroundSnapshotRenderer', () => ({ BackgroundSnapshotRenderer: () => null }));
vi.mock('./components/ModelViewer', () => ({ ModelViewer: () => null }));

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('3mf-katalog-last-seen-version', bundledVersion);
  localStorage.setItem('3mf-katalog-base-dir', '/old');
  localStorage.setItem('3mf-katalog-setup-seen', '1');
  localStorage.setItem('3mf-katalog-view', 'grid');
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd) => {
    if (cmd === 'get_app_version') return '0.15.0';
    if (cmd === 'has_step_preview' || cmd === 'is_preview_build' || cmd === 'get_printer_link_enabled') return false;
    if (cmd === 'register_existing_catalog_base_dir' || cmd === 'check_app_update' || cmd === 'get_last_printer_for_file') return null;
    if (cmd === 'list_file_summaries') return [makeModelFileSummary({ id: 'a', name: 'Alpha.stl' }), makeModelFileSummary({ id: 'b', name: 'Beta.stl' })];
    return [];
  });
});

async function setup() {
  return await act(async () => render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>));
}
const gear = () => screen.getByRole('button', { name: de.settingsTitle });
const settings = () => screen.queryByRole('dialog', { name: de.settingsTitle });


const opened = () => vi.mocked(invoke).mock.calls.filter(([name]) => name === 'open_settings_window');

describe('settings in a window of their own (desktop)', () => {
  beforeEach(() => { Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true }); });
  afterEach(() => { delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__; vi.restoreAllMocks(); });

  it('opens the window instead of the panel when the gear is pressed, with the title in the current language', async () => {
    await setup();
    await act(async () => { fireEvent.click(gear()); });
    expect(opened()).toEqual([['open_settings_window', { section: null, title: de.settingsTitle }]]);
    expect(settings()).toBeNull();
  });

  it('falls back to the panel inside the main window when the window cannot be opened, and logs why', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const normal = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, args) => { if (command === 'open_settings_window') throw new Error('no window'); return normal(command, args); });
    await setup();
    await act(async () => { fireEvent.click(gear()); });
    expect(settings()).toBeVisible();
    expect(error).toHaveBeenCalledWith(expect.stringContaining('showing the panel instead'), expect.any(Error));
  });

  it('shows the panel as before when the app runs without the desktop shell', async () => {
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    await setup();
    fireEvent.click(gear());
    expect(settings()).toBeVisible();
    expect(opened()).toHaveLength(0);
  });
});
