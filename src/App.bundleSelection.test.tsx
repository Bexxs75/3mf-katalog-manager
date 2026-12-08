import { currentVersion as bundledVersion } from './lib/releaseNotes';
import { beforeEach, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import App from './App';
import { LanguageProviderWithDiagnostics } from './test/renderWithDiagnostics';
import { UiDensityProvider } from './hooks/UiDensityContext';
import { de } from './i18n/de';
import { clickBulkMore } from './test/bulkBar';
import { makeFolder, makeModelFile, makeModelFileSummary } from './test/factories';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), convertFileSrc: (path: string) => path }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock('@tauri-apps/api/webview', () => ({ getCurrentWebview: () => ({ onDragDropEvent: vi.fn().mockResolvedValue(() => {}) }) }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));
vi.mock('./components/BackgroundSnapshotRenderer', () => ({ BackgroundSnapshotRenderer: () => null }));
vi.mock('./components/ModelViewer', () => ({ ModelViewer: () => null }));

const folders = [
  makeFolder({ id: 'from', name: 'Eingang', path: '/old/Eingang', parentId: null }),
  makeFolder({ id: 'to', name: 'Fertig', path: '/old/Fertig', parentId: null }),
];
const models = ['1:Alpha', '2:Beta', '3:Gamma', '4:Delta', '5:Epsilon'].map(entry => {
  const [id, name] = entry.split(':');
  return makeModelFile({ id, name: `${name}.3mf`, path: `/old/Eingang/${name}.3mf`, folderId: 'from' });
});
const bundle = (id: string, name: string, ids: string[]) => ({
  id, name, kind: 'parts', createdAt: '2026-11-01T00:00:00Z',
  members: ids.map((fileId, position) => ({ fileId, position, label: null, inTrash: false })),
});
const bundles = [bundle('b1', 'Hafen', ['1', '2']), bundle('b2', 'Turm', ['4', '5'])];
const moveCalls = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'move_files_to_folder')
  .map(([, args]) => { const { fileIds, folderId } = args as { fileIds: string[]; folderId: string }; return { fileIds: [...fileIds].sort(), folderId }; });
const calls = (command: string) => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === command).map(([, args]) => args);

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
    width: 800, height: 400, top: 0, left: 0, right: 800, bottom: 400, x: 0, y: 0, toJSON: () => ({}),
  });
  localStorage.clear();
  localStorage.setItem('3mf-katalog-last-seen-version', bundledVersion);
  localStorage.setItem('3mf-katalog-base-dir', '/old');
  localStorage.setItem('3mf-katalog-setup-seen', '1');
  localStorage.setItem('3mf-katalog-language', 'de');
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === 'get_app_version') return '0.15.0';
    if (cmd === 'has_step_preview' || cmd === 'is_preview_build' || cmd === 'get_printer_link_enabled') return false;
    if (cmd === 'register_existing_catalog_base_dir' || cmd === 'check_app_update' || cmd === 'get_last_printer_for_file') return null;
    if (cmd === 'list_file_summaries') return models.map(makeModelFileSummary);
    if (cmd === 'list_files_by_ids') return models.filter(m => (args as { ids: string[] }).ids.includes(m.id));
    if (cmd === 'list_folders') return folders;
    if (cmd === 'list_bundles') return bundles;
    if (cmd === 'list_collections') return [{ id: 'c1', name: 'Garten', modelCount: 0 }];
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'move_files_to_folder') return (args as { fileIds: string[] }).fileIds.map(id => ({ id, status: 'moved', fromFolderId: 'from', fromPath: '/old/Eingang' }));
    return [];
  });
});

async function start() {
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  await screen.findAllByText('Gamma.3mf');
}
const card = (id: string) => document.querySelector(`[data-bundle-id="${id}"]`) as HTMLElement;
const mark = (id: string) => fireEvent.click(within(card(id)).getByRole('checkbox'));
async function moveToTarget(dialog: HTMLElement) {
  const tree = within(dialog).getByRole('tree', { name: 'Zielordner' });
  fireEvent.keyDown(tree, { key: 'ArrowDown' });
  fireEvent.keyDown(tree, { key: 'ArrowDown' });
  fireEvent.keyDown(tree, { key: 'Enter' });
}

it('moves two marked bundles and a single file in one step from the selection bar', async () => {
  await start();
  mark('b1'); mark('b2');
  fireEvent.click(within(document.querySelector('[data-model-id="3"]') as HTMLElement).getByRole('checkbox'));
  clickBulkMore(de.moveContextLabel);
  await moveToTarget(await screen.findByRole('dialog', { name: '5 Modelle verschieben nach …' }));
  await waitFor(() => expect(moveCalls()).toEqual([{ fileIds: ['1', '2', '3', '4', '5'], folderId: 'to' }]));
});

it('moves the whole selection from the menu of a marked bundle card and only its members from an unmarked card', async () => {
  await start();
  mark('b1'); mark('b2');
  fireEvent.contextMenu(card('b1'));
  fireEvent.click(screen.getByRole('button', { name: de.moveContextLabel }));
  await moveToTarget(await screen.findByRole('dialog', { name: '4 Modelle verschieben nach …' }));
  await waitFor(() => expect(moveCalls()).toEqual([{ fileIds: ['1', '2', '4', '5'], folderId: 'to' }]));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  // After the move nothing stays marked, so the same card acts on its own members.
  fireEvent.contextMenu(card('b2'));
  expect(screen.queryByText(/markierten Modelle/)).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.moveContextLabel }));
  expect(await screen.findByRole('dialog', { name: '2 Modelle verschieben nach …' })).toBeVisible();
});

it('puts every file of a bundle and of the rest of the selection into a collection from the card menu', async () => {
  await start();
  mark('b1'); mark('b2');
  fireEvent.contextMenu(card('b2'));
  fireEvent.click(screen.getByRole('button', { name: de.addToCollectionLabel }));
  fireEvent.click(within(document.querySelector('[data-navigation-menu]') as HTMLElement).getByRole('button', { name: 'Garten' }));
  await waitFor(() => expect(calls('add_files_to_collection')).toEqual([{ collectionId: 'c1', fileIds: ['1', '2', '4', '5'] }]));
});

it('sets the license for all members of one bundle from its card menu and from the selection bar', async () => {
  await start();
  fireEvent.contextMenu(card('b1'));
  fireEvent.click(screen.getByRole('button', { name: de.licenseSet }));
  fireEvent.click(screen.getByRole('button', { name: de.licenseSave }));
  await waitFor(() => expect(calls('set_license').length).toBeGreaterThan(0));
  const first = calls('set_license')[0] as { fileIds: string[] };
  expect([...first.fileIds].sort()).toEqual(['1', '2']);
});
