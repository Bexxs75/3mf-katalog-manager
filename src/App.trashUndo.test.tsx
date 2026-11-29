import { currentVersion as bundledVersion } from './lib/releaseNotes';
import { beforeEach, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import App from './App';
import { LanguageProviderWithDiagnostics } from './test/renderWithDiagnostics';
import { UiDensityProvider } from './hooks/UiDensityContext';
import { de } from './i18n/de';
import { makeFolder, makeModelFile, makeModelFileSummary } from './test/factories';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), convertFileSrc: (path: string) => path }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock('@tauri-apps/api/webview', () => ({ getCurrentWebview: () => ({ onDragDropEvent: vi.fn().mockResolvedValue(() => {}) }) }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));
vi.mock('./components/BackgroundSnapshotRenderer', () => ({ BackgroundSnapshotRenderer: () => null }));
vi.mock('./components/ModelViewer', () => ({ ModelViewer: () => null }));

const folders = [
  makeFolder({ id: 'from', name: 'Alt', path: '/old/Alt', parentId: null }),
  makeFolder({ id: 'to', name: 'Druckerteile', path: '/old/Druckerteile', parentId: null }),
];
const models = [
  makeModelFile({ id: '1', name: 'Halter.3mf', folderId: 'from' }),
  makeModelFile({ id: '2', name: 'Clip.3mf', folderId: 'from' }),
];
// The stand-in backend: which models sit in the trash, and what a restore answers.
let trashed: Set<string>;
let restoreAnswer: (ids: string[]) => { id: string; status: string; reason?: string }[];
const callsOf = (command: string) => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === command).map(([, args]) => args as { fileIds: string[]; folderId?: string });
const sortedIds = (command: string) => callsOf(command).map(args => [...args.fileIds].sort());

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
    width: 800, height: 400, top: 0, left: 0, right: 800, bottom: 400, x: 0, y: 0, toJSON: () => ({}),
  });
  localStorage.clear();
  localStorage.setItem('3mf-katalog-last-seen-version', bundledVersion);
  localStorage.setItem('3mf-katalog-base-dir', '/old');
  localStorage.setItem('3mf-katalog-setup-seen', '1');
  trashed = new Set();
  restoreAnswer = (ids) => ids.map((id) => ({ id, status: 'restored' }));
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    const active = models.filter((model) => !trashed.has(model.id));
    if (cmd === 'get_app_version') return '0.19.1';
    if (cmd === 'has_step_preview' || cmd === 'is_preview_build' || cmd === 'get_printer_link_enabled') return false;
    if (cmd === 'register_existing_catalog_base_dir' || cmd === 'check_app_update' || cmd === 'get_last_printer_for_file') return null;
    if (cmd === 'list_file_summaries') return active.map(makeModelFileSummary);
    if (cmd === 'list_files_by_ids') return active;
    if (cmd === 'list_trash') return models.filter((model) => trashed.has(model.id));
    if (cmd === 'list_folders') return folders;
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'delete_file') { trashed.add((args as { fileId: string }).fileId); return null; }
    if (cmd === 'delete_files') { for (const id of (args as { fileIds: string[] }).fileIds) trashed.add(id); return null; }
    if (cmd === 'folder_trash_summary') return { name: 'Alt', subfolderCount: 0, modelCount: 2, otherFileCount: 0, otherFileCountTruncated: false, isCatalogRootOrAncestor: false };
    if (cmd === 'trash_folder') {
      for (const model of models) trashed.add(model.id);
      return { trashedModelCount: 2, trashedFileIds: ['1', '2'], failed: [], removedFolderCount: 1, keptOnDisk: [] };
    }
    if (cmd === 'restore_files') {
      const answer = restoreAnswer((args as { fileIds: string[] }).fileIds);
      for (const item of answer) if (item.status !== 'failed') trashed.delete(item.id);
      return answer;
    }
    if (cmd === 'move_files_to_folder') {
      return (args as { fileIds: string[] }).fileIds.map((id) => ({ id, status: 'moved', fromFolderId: 'from', fromPath: '/old/Alt' }));
    }
    return [];
  });
});

async function start() {
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  await screen.findAllByText('Halter.3mf');
}
const key = (init: KeyboardEventInit, target: EventTarget = document.body) =>
  act(async () => { target.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init })); });
const card = (id: string) => document.querySelector<HTMLElement>(`[data-model-id="${id}"]`);

/** Shift+Delete on the selected card, then the confirmation in its menu. */
async function trashSingle(id: string) {
  fireEvent.click(card(id)!);
  await key({ key: 'Delete', shiftKey: true }, card(id)!);
  const confirm = (await screen.findAllByRole('button', { name: 'In den Papierkorb' })).find(button => button.closest('[data-navigation-menu]'))!;
  await act(async () => { fireEvent.click(confirm); });
}
async function trashSelection() {
  await key({ key: 'a', ctrlKey: true });
  fireEvent.click(screen.getByRole('button', { name: de.modelMenuTrash }));
  await act(async () => { fireEvent.click(screen.getByRole('button', { name: de.modelMenuTrash })); });
}

it('offers undo after trashing one model and the button brings it back', async () => {
  await start();
  await trashSingle('1');
  await waitFor(() => expect(callsOf('delete_file')).toEqual([{ fileId: '1' }]));
  const toast = await screen.findByText('1 Modell in den Papierkorb gelegt.');
  expect(toast).toBeVisible();
  await waitFor(() => expect(card('1')).toBeNull());

  await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Rückgängig' })); });
  await waitFor(() => expect(callsOf('restore_files')).toEqual([{ fileIds: ['1'] }]));
  expect(await screen.findByText('1 Modell aus dem Papierkorb zurückgeholt.')).toBeVisible();
  await waitFor(() => expect(card('1')).not.toBeNull());
  expect(screen.queryByRole('button', { name: 'Rückgängig' })).toBeNull();
});

it('offers undo after trashing a selection and Ctrl+Z brings exactly these models back', async () => {
  await start();
  await trashSelection();
  await waitFor(() => expect(sortedIds('delete_files')).toEqual([['1', '2']]));
  expect(await screen.findByText('2 Modelle in den Papierkorb gelegt.')).toBeVisible();
  expect(screen.getByRole('button', { name: 'Rückgängig' })).toBeVisible();

  await key({ key: 'z', ctrlKey: true });
  await waitFor(() => expect(sortedIds('restore_files')).toEqual([['1', '2']]));
  expect(await screen.findByText('2 Modelle aus dem Papierkorb zurückgeholt.')).toBeVisible();
  await waitFor(() => expect(card('1')).not.toBeNull());
  expect(card('2')).not.toBeNull();
  // Nothing left to undo.
  await key({ key: 'z', ctrlKey: true });
  expect(callsOf('restore_files')).toHaveLength(1);
});

it('reports a partial undo with the reason and leaves the rest in the trash', async () => {
  restoreAnswer = (ids) => ids.map((id) => id === '2' ? { id, status: 'failed', reason: 'source_missing' } : { id, status: 'restored' });
  await start();
  await trashSelection();
  await screen.findByText('2 Modelle in den Papierkorb gelegt.');
  await key({ key: 'z', ctrlKey: true });
  const alert = await screen.findByRole('alert');
  expect(alert).toHaveTextContent('Rückgängig: 1 von 2 zurückgelegt, der Rest nicht möglich: Datei fehlt auf der Festplatte');
  await waitFor(() => expect(card('1')).not.toBeNull());
  expect(card('2')).toBeNull();
});

it('offers undo in the folder trash notice and brings the folder\'s models back', async () => {
  await start();
  const row = screen.getAllByText('Alt').map(element => element.closest<HTMLElement>('[tabindex]')).find(Boolean)!;
  fireEvent.contextMenu(row);
  fireEvent.click(screen.getByRole('menuitem', { name: 'In den Papierkorb legen …' }));
  const dialog = await screen.findByRole('dialog');
  const confirm = await within(dialog).findByRole('button', { name: de.trashFolderConfirm });
  await act(async () => { fireEvent.click(confirm); });
  await waitFor(() => expect(callsOf('trash_folder')).toHaveLength(1));
  const notice = (await screen.findByText('2 Modelle in den Papierkorb gelegt.')).closest('[role="status"]') as HTMLElement;

  await act(async () => { fireEvent.click(within(notice).getByRole('button', { name: 'Rückgängig' })); });
  await waitFor(() => expect(sortedIds('restore_files')).toEqual([['1', '2']]));
  expect(await screen.findByText('2 Modelle aus dem Papierkorb zurückgeholt.')).toBeVisible();
  await waitFor(() => expect(card('1')).not.toBeNull());
});

it('keeps the move undo intact: Ctrl+Z first brings the trashed model back, then undoes the move', async () => {
  await start();
  await key({ key: 'a', ctrlKey: true });
  await key({ key: 'm' });
  const tree = within(await screen.findByRole('dialog')).getByRole('tree', { name: 'Zielordner' });
  fireEvent.keyDown(tree, { key: 'ArrowDown' });
  fireEvent.keyDown(tree, { key: 'ArrowDown' });
  fireEvent.keyDown(tree, { key: 'Enter' });
  await screen.findByText('2 Modelle nach „Druckerteile“ verschoben.');
  await key({ key: 'Escape' });

  await trashSingle('1');
  await screen.findByText('1 Modell in den Papierkorb gelegt.');
  expect(screen.queryByText('2 Modelle nach „Druckerteile“ verschoben.')).toBeNull();

  await key({ key: 'z', ctrlKey: true });
  await waitFor(() => expect(callsOf('restore_files')).toEqual([{ fileIds: ['1'] }]));
  expect(callsOf('move_files_to_folder')).toHaveLength(1);
  await screen.findByText('1 Modell aus dem Papierkorb zurückgeholt.');

  await key({ key: 'z', ctrlKey: true });
  await waitFor(() => expect(callsOf('move_files_to_folder')).toHaveLength(2));
  expect({ ...callsOf('move_files_to_folder')[1], fileIds: [...callsOf('move_files_to_folder')[1].fileIds].sort() }).toEqual({ fileIds: ['1', '2'], folderId: 'from' });
  expect(await screen.findByText('Verschieben rückgängig: 2 Modelle zurückgelegt.')).toBeVisible();
});

it('restores everything from the trash view with "Alle wiederherstellen"', async () => {
  trashed = new Set(['1', '2']);
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  await act(async () => { fireEvent.click(await screen.findByRole('button', { name: new RegExp(de.trashHeading) })); });
  await act(async () => { fireEvent.click(await screen.findByRole('button', { name: 'Alle wiederherstellen' })); });
  await waitFor(() => expect(sortedIds('restore_files')).toEqual([['1', '2']]));
  expect(await screen.findByText('2 Modelle aus dem Papierkorb zurückgeholt.')).toBeVisible();
});

it('keeps an entry whose file is missing visible after "Alle wiederherstellen" and removes just that entry (Fix #120)', async () => {
  trashed = new Set(['1', '2']);
  restoreAnswer = (ids) => ids.map((id) => id === '2' ? { id, status: 'failed', reason: 'source_missing' } : { id, status: 'restored' });
  vi.mocked(invoke).mockImplementation(((impl) => async (cmd: string, args?: unknown) => {
    if (cmd === 'delete_file_permanently') { trashed.delete((args as { fileId: string }).fileId); return null; }
    return impl(cmd, args as never);
  })(vi.mocked(invoke).getMockImplementation()!) as never);
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  await act(async () => { fireEvent.click(await screen.findByRole('button', { name: new RegExp(de.trashHeading) })); });
  await act(async () => { fireEvent.click(await screen.findByRole('button', { name: 'Alle wiederherstellen' })); });
  const notice = (await screen.findAllByRole('alert')).find(element => element.textContent?.includes('nicht wiederhergestellt'))!;
  expect(notice).toHaveTextContent('1 Eintrag konnte nicht wiederhergestellt werden:');
  expect(notice).toHaveTextContent('Clip.3mf – Datei fehlt auf der Festplatte');
  await act(async () => { fireEvent.click(within(notice).getByRole('button', { name: 'Eintrag „Clip.3mf“ entfernen' })); });
  await waitFor(() => expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'delete_file_permanently').map(([, args]) => args)).toEqual([{ fileId: '2' }]));
  await waitFor(() => expect(screen.queryByText(/nicht wiederhergestellt/)).toBeNull());
});
