import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../../test/renderWithDiagnostics';
import { UiDensityProvider } from '../../hooks/UiDensityContext';
import { de } from '../../i18n/de';
import { initializeUiSettings, resetUiSettings, uiSettings } from '../../lib/uiSettings';
import { SAVE_DELAY_MS } from '../../lib/modelPicker';
import ModelPickerWindowApp, { SETTLE_MS, SIZE_SAVE_DELAY_MS } from './ModelPickerWindowApp';

const bus = vi.hoisted(() => ({ handlers: new Map<string, (event: { payload: unknown }) => void>(), emit: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('../../lib/events', () => ({ listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => { bus.handlers.set(name, handler); return () => {}; }), emit: bus.emit }));
vi.mock('../ModelViewer', () => ({ ModelViewer: () => null }));

const summary = (id: string, name: string, extra = {}) => ({ id, name, path: `/x/${name}`, folderId: '', fileType: name.split('.').pop(), materials: [], fileSizeBytes: 10, importedAt: '2026-01-01T00:00:00Z', fileModifiedAt: null, dimensionsMm: null, volumeCm3: null, objectCount: null, ...extra });
let summaries = [summary('1', 'Box.stl'), summary('2', 'Turm.3mf')];
let failing = false;
const calls = (command: string) => vi.mocked(invoke).mock.calls.filter(([name]) => name === command).map(([, args]) => args);

/** What the window may call, as `window_access.rs` lists it: anything else must not even be tried. */
const ALLOWED = new Set(['model_picker_ready', 'set_model_picker_title', 'choose_picked_model', 'close_model_picker_window', 'get_model_picker_prefs', 'set_model_picker_prefs',
  'set_model_picker_size', 'get_verbose_logging', 'list_file_summaries', 'list_folders', 'list_file_images', 'get_model_geometry', 'get_ui_settings', 'get_runtime_environment']);

beforeEach(async () => {
  localStorage.clear();
  localStorage.setItem('3mf-katalog-language', 'de');
  bus.handlers.clear(); bus.emit.mockReset();
  failing = false;
  summaries = [summary('1', 'Box.stl'), summary('2', 'Turm.3mf')];
  vi.stubGlobal('__TAURI_INTERNALS__', {});
  window.history.replaceState(null, '', '/?window=model-picker&current=2');
  vi.mocked(invoke).mockReset().mockImplementation(async command => {
    if (command === 'list_file_summaries') { if (failing) throw new Error('locked'); return summaries; }
    if (command === 'list_folders' || command === 'list_file_images') return [];
    if (command === 'get_ui_settings') return { schema_version: 1, migrated_from_webview: false, values: { '3mf-katalog-language': 'de' } };
    return null;
  });
  resetUiSettings();
  await initializeUiSettings();
});
afterEach(() => {
  expect(vi.mocked(invoke).mock.calls.map(([name]) => name).filter(name => !ALLOWED.has(name))).toEqual([]);
  // The window has no right to send events either.
  expect(bus.emit).not.toHaveBeenCalled();
  resetUiSettings();
  vi.useRealTimers(); vi.unstubAllGlobals();
  window.history.replaceState(null, '', '/');
});
const show = async () => {
  const view = render(<LanguageProvider><UiDensityProvider><ModelPickerWindowApp /></UiDensityProvider></LanguageProvider>);
  await act(async () => { await Promise.resolve(); });
  return view;
};

it('loads the catalog itself, selects the current model and focuses the search', async () => {
  await show();
  expect(await screen.findByRole('option', { name: 'Turm.3mf' })).toHaveAttribute('aria-selected', 'true');
  expect(screen.getByRole('combobox', { name: de.splitterAreaSearch })).toHaveFocus();
  expect(calls('set_model_picker_title')).toEqual([{ title: de.splitterAreaPick }]);
});

it('stores the view before it hands over the model', async () => {
  await show();
  await screen.findAllByRole('option');
  fireEvent.click(screen.getByRole('button', { name: de.sortNameAsc }));
  fireEvent.doubleClick(screen.getByRole('option', { name: 'Box.stl' }));
  await waitFor(() => expect(calls('choose_picked_model')).toEqual([{ id: '1' }]));
  const order = vi.mocked(invoke).mock.calls.map(([name]) => name);
  expect(order.indexOf('set_model_picker_prefs')).toBeGreaterThan(-1);
  expect(order.indexOf('set_model_picker_prefs')).toBeLessThan(order.indexOf('choose_picked_model'));
});

it('says that the file is missing when taking the model fails for that reason, also without the 3D view', async () => {
  await show();
  const apply = await screen.findByRole('button', { name: de.mcApply });
  const answer = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (command, ...rest) => {
    if (command === 'choose_picked_model') throw { message: 'fileNotFound', code: 'notFound', expected: true };
    return answer(command, ...rest);
  });
  fireEvent.click(apply);
  expect(await screen.findByText(de.mcFileMissing)).toBeInTheDocument();
  expect(apply).toBeDisabled();
  fireEvent.click(screen.getByRole('option', { name: 'Box.stl' }));
  expect(apply).toBeEnabled();
});

it.each([{ key: 'Escape' }, { key: 'w', ctrlKey: true }])('closes with %o', async key => {
  await show();
  await screen.findAllByRole('option');
  fireEvent.keyDown(document.activeElement!, key);
  await waitFor(() => expect(calls('close_model_picker_window')).toHaveLength(1));
});

it('reads the list again when the main window says so', async () => {
  await show();
  await screen.findAllByRole('option');
  summaries = [...summaries, summary('3', 'Neu.stl')];
  act(() => bus.handlers.get('model-picker-catalog-changed')!({ payload: null }));
  expect(await screen.findByRole('option', { name: 'Neu.stl' })).toBeInTheDocument();
});

it('says so when the catalog cannot be read and can still be closed', async () => {
  failing = true;
  await show();
  expect(await screen.findByRole('alert')).toHaveTextContent(de.mcLoadFailed);
  fireEvent.click(screen.getByRole('button', { name: de.cancel }));
  await waitFor(() => expect(calls('close_model_picker_window')).toHaveLength(1));
});

it('does not go on offering an old list when reading it again failed', async () => {
  await show();
  await screen.findAllByRole('option');
  fireEvent.click(screen.getByRole('button', { name: de.sortNameAsc }));
  failing = true;
  act(() => bus.handlers.get('model-picker-catalog-changed')!({ payload: null }));
  expect(await screen.findByRole('alert')).toHaveTextContent(de.mcLoadFailed);
  expect(screen.queryByRole('option')).toBeNull();
  failing = false;
  fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
  expect(await screen.findByRole('option', { name: 'Box.stl' })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: de.sortNameDesc })).toBeInTheDocument();
});

it('follows the settings of the main window but never stores one', async () => {
  await show();
  await screen.findAllByRole('option');
  act(() => bus.handlers.get('settings-changed')!({ payload: { source: 'main', kind: 'ui', key: '3mf-katalog-theme', value: 'dark', rev: 9 } }));
  expect(document.documentElement).toHaveAttribute('data-app', 'dark');
  act(() => uiSettings.setItem('3mf-katalog-viewer-color-mode', 'gray'));
  expect(uiSettings.getItem('3mf-katalog-viewer-color-mode')).toBe('gray');
  await new Promise(resolve => setTimeout(resolve, SAVE_DELAY_MS + 50));
  expect(calls('set_ui_setting')).toEqual([]);
});

it('stores a size the user gave the window, not the one it settles into', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date', 'requestAnimationFrame', 'cancelAnimationFrame'] });
  await show();
  await act(async () => { await vi.advanceTimersByTimeAsync(300); });
  expect(calls('model_picker_ready')).toHaveLength(1);
  fireEvent(window, new Event('resize'));
  await act(async () => { await vi.advanceTimersByTimeAsync(SETTLE_MS); });
  expect(calls('set_model_picker_size')).toEqual([]);
  Object.assign(window, { innerWidth: 1234, innerHeight: 777 });
  fireEvent(window, new Event('resize'));
  await act(async () => { await vi.advanceTimersByTimeAsync(SIZE_SAVE_DELAY_MS); });
  expect(calls('set_model_picker_size')).toEqual([{ width: 1234, height: 777 }]);
});
