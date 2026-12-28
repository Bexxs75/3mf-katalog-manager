import { uiSettings } from './lib/uiSettings';
import { currentVersion as bundledVersion } from './lib/releaseNotes';
import { beforeEach, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import App from './App';
import { LanguageProviderWithDiagnostics } from './test/renderWithDiagnostics';
import { UiDensityProvider } from './hooks/UiDensityContext';
import { de } from './i18n/de';
import { makeModelFile, makeModelFileSummary } from './test/factories';
import { clickBulkMore } from './test/bulkBar';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), convertFileSrc: (path: string) => path }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock('@tauri-apps/api/webview', () => ({ getCurrentWebview: () => ({ onDragDropEvent: vi.fn().mockResolvedValue(() => {}) }) }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));
// WebGL rendering is unrelated to catalog actions and unavailable in jsdom.
vi.mock('./components/BackgroundSnapshotRenderer', () => ({ BackgroundSnapshotRenderer: () => null }));
vi.mock('./components/ModelViewer', () => ({ ModelViewer: () => null }));

beforeEach(() => {
  // jsdom has no layout; visible catalog interactions need a measured grid.
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
    width: 800, height: 400, top: 0, left: 0, right: 800, bottom: 400, x: 0, y: 0, toJSON: () => ({}),
  });
  localStorage.clear();
  uiSettings.setItem('3mf-katalog-last-seen-version', bundledVersion);
  uiSettings.setItem('3mf-katalog-base-dir', '/old');
  uiSettings.setItem('3mf-katalog-setup-seen', '1');
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd) => {
    if (cmd === 'get_app_version') return '0.15.0';
    if (cmd === 'has_step_preview' || cmd === 'is_preview_build' || cmd === 'get_printer_link_enabled') return false;
    if (cmd === 'register_existing_catalog_base_dir' || cmd === 'check_app_update' || cmd === 'get_last_printer_for_file') return null;
    if (cmd === 'reset_catalog') return { modelCount: 0, folderCount: 0 };
    return [];
  });
});

it('opens first-run setup after reset and reloads catalog data', async () => {
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  fireEvent.click(screen.getByRole('button', { name: de.settingsTitle }));
  fireEvent.click(document.querySelector<HTMLElement>('[data-settings-nav-item="reset"]')!);
  fireEvent.click(screen.getByText('Katalog zurücksetzen …'));
  fireEvent.click(within(screen.getByRole('dialog', { name: de.resetCatalogQuestion })).getByRole('button', { name: de.resetConfirm }));
  expect(await screen.findByText(de.catalogSetupAdoptTitle)).toBeTruthy();
  expect(uiSettings.getItem('3mf-katalog-base-dir')).toBeNull();
  expect(uiSettings.getItem('3mf-katalog-setup-seen')).toBeNull();
  expect(invoke).toHaveBeenCalledWith('reset_catalog');
  await waitFor(() => expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'list_folders').length).toBeGreaterThan(1));
});


it('removes a model through the actual context menu and reloads the catalog', async () => {
  const model = makeModelFile({ id: '1', name: 'Cube.stl' });
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  let removed = false;
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === 'list_file_summaries') return removed ? [] : [makeModelFileSummary(model)];
    if (cmd === 'list_files_by_ids') return removed ? [] : [model];
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'remove_files_from_catalog') { removed = true; return 1; }
    return fallback(cmd, args);
  });
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  fireEvent.contextMenu((await screen.findAllByText('Cube.stl'))[0]);
  fireEvent.click(screen.getByText('Aus Katalog entfernen'));
  fireEvent.click(screen.getByText('Entfernen'));
  await waitFor(() => expect(screen.queryAllByText('Cube.stl')).toHaveLength(0));
  expect(invoke).toHaveBeenCalledWith('remove_files_from_catalog', { fileIds: ['1'] });
  expect(invoke).not.toHaveBeenCalledWith('delete_file', expect.anything());
});


it('offers "Undo" after removing a model from the catalog and brings it back through restore_files (issue #104)', async () => {
  const model = makeModelFile({ id: '1', name: 'Cube.stl' });
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  let removed = false;
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === 'list_file_summaries') return removed ? [] : [makeModelFileSummary(model)];
    if (cmd === 'list_files_by_ids') return removed ? [] : [model];
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'remove_files_from_catalog') { removed = true; return { removed: 1 }; }
    if (cmd === 'restore_files') { removed = false; return (args as { fileIds: string[] }).fileIds.map(id => ({ id, status: 'restored' })); }
    return fallback(cmd, args);
  });
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  fireEvent.contextMenu((await screen.findAllByText('Cube.stl'))[0]);
  fireEvent.click(screen.getByText('Aus Katalog entfernen'));
  fireEvent.click(screen.getByText('Entfernen'));
  await waitFor(() => expect(screen.queryAllByText('Cube.stl')).toHaveLength(0));
  expect(await screen.findByText('1 Modell aus dem Katalog entfernt.')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: de.undoButton }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('restore_files', { fileIds: ['1'] }));
  await waitFor(() => expect(screen.queryAllByText('Cube.stl').length).toBeGreaterThan(0));
});

// Counter-check: a failed removal offers no "Undo" and says nothing was removed.
it('shows no "Undo" notice when the removal fails (issue #104)', async () => {
  const model = makeModelFile({ id: '1', name: 'Cube.stl' });
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === 'list_file_summaries') return [makeModelFileSummary(model)];
    if (cmd === 'list_files_by_ids') return [model];
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'remove_files_from_catalog') throw new Error('boom');
    return fallback(cmd, args);
  });
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  fireEvent.contextMenu((await screen.findAllByText('Cube.stl'))[0]);
  fireEvent.click(screen.getByText('Aus Katalog entfernen'));
  fireEvent.click(screen.getByText('Entfernen'));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('remove_files_from_catalog', { fileIds: ['1'] }));
  expect(screen.queryByText('1 Modell aus dem Katalog entfernt.')).toBeNull();
  expect(screen.queryByRole('button', { name: de.undoButton })).toBeNull();
});

// Issue #103: the list that replaces the models after a removal does not bring the cached pictures back.
// Here every picture request fails three times (the attempts of the hook run out) while the other reloads
// after the removal are still busy; the cards must get their pictures anyway once those reloads are done.
it('asks again for the pictures of the remaining cards once the reload after a removal is done (issue #103)', async () => {
  uiSettings.setItem('3mf-katalog-view', 'grid');
  const models = ['1', '2', '3'].map(id => makeModelFile({ id, name: `M${id}.stl`, thumbnailImage: null }));
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  const removedIds = new Set<string>();
  let failures = 0;
  const delay = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    // The trash reload is slow, so "the reload is done" comes after the picture attempts ran out.
    await delay(cmd === 'list_trash' && removedIds.size > 0 ? 1500 : 5);
    const alive = models.filter(model => !removedIds.has(model.id));
    if (cmd === 'list_file_summaries') return alive.map(model => ({ ...makeModelFileSummary(model), hasThumbnail: true }));
    if (cmd === 'list_files_by_ids') return alive.filter(model => (args as { ids: string[] }).ids.includes(model.id));
    if (cmd === 'list_file_images') {
      if (removedIds.size > 0 && failures < 3) { failures++; throw new Error('busy'); }
      return (args as { ids: string[] }).ids.map(id => ({ id, thumbnailImage: `data:thumb-${id}`, renderSnapshotImage: null, customImage: null }));
    }
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'remove_files_from_catalog') { (args as { fileIds: string[] }).fileIds.forEach(id => removedIds.add(id)); return { removed: 1 }; }
    return fallback(cmd, args);
  });
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  const thumbs = () => Array.from(document.querySelectorAll('img')).map(img => img.getAttribute('src')).filter(src => src?.startsWith('data:thumb-')).sort();
  await waitFor(() => expect(thumbs()).toEqual(['data:thumb-1', 'data:thumb-2', 'data:thumb-3']));
  fireEvent.contextMenu((await screen.findAllByText('M1.stl'))[0]);
  fireEvent.click(screen.getByText('Aus Katalog entfernen'));
  fireEvent.click(screen.getByText('Entfernen'));
  await waitFor(() => expect(screen.queryAllByText('M1.stl')).toHaveLength(0));
  // The old pictures of the two remaining cards are still there right after the removal: wait for the
  // failed requests first, then for the pictures that come back after them.
  await waitFor(() => expect(failures).toBe(3), { timeout: 4000 });
  await waitFor(() => expect(thumbs()).toEqual(['data:thumb-2', 'data:thumb-3']), { timeout: 4000 });
}, 8000);

it.each([['grid', 'menu', 3], ['groupedGrid', 'menu', 3], ['grid', 'bulk', 3], ['groupedGrid', 'bulk', 3], ['grid', 'menu', 130], ['groupedGrid', 'bulk', 130]] as const)('keeps the preview images of the other cards after removing a model (issue #103, %s, %s, %i models)', async (view, way, n) => {
  uiSettings.setItem('3mf-katalog-view', view);
  const models = Array.from({ length: n }, (_, i) => String(i + 1)).map(id => makeModelFile({ id, name: `M${id}.stl`, thumbnailImage: null }));
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  const removedIds = new Set<string>();
  const delay = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    await delay(cmd === 'list_file_images' ? 40 : 5);
    const alive = models.filter(model => !removedIds.has(model.id));
    if (cmd === 'list_file_summaries') return alive.map(model => ({ ...makeModelFileSummary(model), hasThumbnail: true }));
    if (cmd === 'list_files_by_ids') return alive.filter(model => (args as { ids: string[] }).ids.includes(model.id));
    if (cmd === 'list_file_images') return (args as { ids: string[] }).ids.map(id => ({ id, thumbnailImage: `data:thumb-${id}`, renderSnapshotImage: null, customImage: null }));
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'remove_files_from_catalog') { (args as { fileIds: string[] }).fileIds.forEach(id => removedIds.add(id)); return 1; }
    return fallback(cmd, args);
  });
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  const thumbs = () => Array.from(document.querySelectorAll('img')).map(img => img.getAttribute('src')).filter(src => src?.startsWith('data:thumb-')).sort();
  // The first pictures, the removed model's among them, must be there before the comparison starts.
  await waitFor(() => expect(thumbs()).toContain('data:thumb-1'));
  await new Promise(resolve => setTimeout(resolve, 300));
  const before = thumbs();
  const shownNames = before.map(src => `M${src!.slice('data:thumb-'.length)}.stl`);
  expect(before).toContain('data:thumb-1');
  if (way === 'menu') {
    fireEvent.contextMenu((await screen.findAllByText('M1.stl'))[0]);
    fireEvent.click(screen.getByText('Aus Katalog entfernen'));
  } else {
    fireEvent.click(screen.getAllByRole('checkbox')[0]);
    clickBulkMore('Aus Katalog entfernen');
  }
  fireEvent.click(screen.getByText('Entfernen'));
  await waitFor(() => expect(screen.queryAllByText('M1.stl')).toHaveLength(0));
  await new Promise(resolve => setTimeout(resolve, 600));
  // Every card that is still on screen shows its picture again.
  const cardsWithoutPicture = () => shownNames.filter(name => name !== 'M1.stl' && screen.queryAllByText(name).length > 0)
    .filter(name => !thumbs().includes(`data:thumb-${name.slice(1, -4)}`));
  await waitFor(() => expect(cardsWithoutPicture()).toEqual([]));
  expect(thumbs()).not.toContain('data:thumb-1');
  expect(thumbs().length).toBeGreaterThan(0);
});

it('removes a bulk selection through the new command and clears the toolbar', async () => {
  const model = makeModelFile({ id: '1', name: 'Cube.stl' });
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  let removed = false;
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === 'list_file_summaries') return removed ? [] : [makeModelFileSummary(model)];
    if (cmd === 'list_files_by_ids') return removed ? [] : [model];
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'remove_files_from_catalog') { removed = true; return 1; }
    return fallback(cmd, args);
  });
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  fireEvent.click(screen.getAllByRole('checkbox')[0]);
  clickBulkMore('Aus Katalog entfernen');
  expect(screen.getByTestId('bulk-remove-question')).toHaveTextContent('1 Modell aus dem Katalog entfernen?');
  fireEvent.click(screen.getByText('Entfernen'));
  await waitFor(() => expect(screen.queryAllByText('Cube.stl')).toHaveLength(0));
  expect(screen.queryByRole('menuitem', { name: 'Aus Katalog entfernen' })).toBeNull();
  // Nothing is left to select, so the always-visible bar is gone as well.
  expect(screen.queryByRole('toolbar')).toBeNull();
  expect(invoke).toHaveBeenCalledWith('remove_files_from_catalog', { fileIds: ['1'] });
});

it.each([
  ['Als gedruckt markieren', 'set_print_status'],
  ['Zu Favoriten hinzufügen', 'set_favorite'],
  ['Zur Warteschlange hinzufügen', 'add_to_queue'],
  ['In den Papierkorb', 'delete_file'],
  ['Aus Katalog entfernen', 'remove_files_from_catalog'],
])('context action %s applies to every selected model, excluding other models', async (label, command) => {
  const models = ['a', 'b', 'c'].map(id => makeModelFile({ id, name: `${id}.stl`, path: `/old/${id}.stl`, favorite: false, printStatus: 'not_printed', queuePosition: null }));
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === 'list_file_summaries') return models.map(makeModelFileSummary);
    if (cmd === 'list_files_by_ids') return models.filter(model => (args as { fileIds: string[] }).fileIds.includes(model.id));
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'add_to_queue') return 1;
    if (cmd === 'remove_files_from_catalog') return 2;
    return fallback(cmd, args);
  });
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  const countsBefore = vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'list_collections').length;
  for (const id of ['a', 'b']) fireEvent.click(document.querySelector(`[data-model-id="${id}"] input[type="checkbox"]`)!);
  fireEvent.contextMenu(document.querySelector('[data-model-id="b"]')!);
  fireEvent.click(screen.getByRole('button', { name: `${label} (2 Modelle)` }));
  if (command === 'delete_file') fireEvent.click(screen.getAllByRole('button', { name: 'In den Papierkorb' }).find(button => button.closest('[data-navigation-menu]'))!);
  if (command === 'remove_files_from_catalog') fireEvent.click(screen.getByRole('button', { name: 'Entfernen' }));
  await waitFor(() => {
    const calls = vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === command).map(([, args]) => args);
    if (command === 'delete_file') {
      expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'list_collections').length).toBeGreaterThan(countsBefore);
    }
    if (command === 'remove_files_from_catalog') expect(calls).toEqual([{ fileIds: ['a', 'b'] }]);
    else expect(calls.map(args => (args as { fileId: string }).fileId).sort()).toEqual(['a', 'b']);
  });
});

it('toggles favorites directly in the list row without opening the model', async () => {
  uiSettings.setItem('3mf-katalog-view', 'groupedList');
  const model = makeModelFile({ id: 'a', name: 'list.stl', favorite: false });
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === 'set_favorite') { model.favorite = true; return; }
    if (cmd === 'list_file_summaries') return [makeModelFileSummary(model)];
    if (cmd === 'list_files_by_ids') return [model];
    if (cmd === 'list_all_file_tags') return {};
    return fallback(cmd, args);
  });
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  const row = document.querySelector('[data-model-id="a"]')!;
  fireEvent.click(row.querySelector('button[aria-pressed="false"]')!);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('set_favorite', { fileId: 'a', favorite: true }));
  expect(document.querySelector('[data-model-id="a"] button[aria-pressed="true"]')).toHaveAttribute('aria-label', de.favoriteRemove);
});
