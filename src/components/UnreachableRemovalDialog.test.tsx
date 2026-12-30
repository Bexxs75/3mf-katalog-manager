import { render, screen, fireEvent, cleanup, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { LanguageProvider } from '../i18n/LanguageContext';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { es } from '../i18n/es';
import { fr } from '../i18n/fr';
import * as filesApi from '../lib/api/files';
import { trashFolder } from '../lib/api/folders';
import { UnreachableRemovalDialog } from './UnreachableRemovalDialog';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

const offline = { message: 'storageOffline', expected: true, params: ['/nas/Modelle'] };
const calls = () => vi.mocked(invoke).mock.calls.map(call => call[0]);
/** The backend as the test needs it: `delete` answers per command, everything else is recorded. */
function backend(answers: Record<string, (args: unknown) => unknown>) {
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    const answer = answers[command];
    if (!answer) throw new Error(`unexpected command ${command}`);
    return answer(args);
  });
}
const mount = () => render(<LanguageProvider><UnreachableRemovalDialog /></LanguageProvider>);
const dialog = () => screen.findByRole('dialog', { name: de.unreachableRemoveTitle });

beforeEach(() => { vi.mocked(invoke).mockReset(); });
afterEach(cleanup);

it('asks before anything changes, names the folder and defaults to cancel', async () => {
  backend({ delete_file: () => { throw offline; } });
  mount();
  const pending = filesApi.deleteFile('7');
  const box = await dialog();
  expect(box).toHaveTextContent(de.unreachableRemoveFolder.replace('{folder}', '/nas/Modelle'));
  expect(box).toHaveTextContent(de.unreachableRemoveHint);
  await waitFor(() => expect(screen.getByRole('button', { name: de.cancel })).toHaveFocus());
  fireEvent.click(screen.getByRole('button', { name: de.cancel }));
  await expect(pending).rejects.toBe(offline);
  expect(calls()).toEqual(['delete_file']);
  expect(screen.queryByRole('dialog')).toBeNull();
});

it('closing the dialog with Escape changes nothing either', async () => {
  backend({ delete_files: () => { throw { message: 'catalogRootNotMounted', expected: true, params: ['/mnt/katalog'] }; } });
  mount();
  const pending = filesApi.deleteFiles(['1', '2']);
  fireEvent.keyDown(await dialog(), { key: 'Escape' });
  await expect(pending).rejects.toMatchObject({ message: 'catalogRootNotMounted' });
  expect(calls()).toEqual(['delete_files']);
});

it('removes the entries from the catalog only after the confirmation', async () => {
  const removal = vi.fn(() => ({ fileIds: ['1', '2'] }));
  backend({ delete_files: () => { throw offline; }, remove_unreachable_files: removal });
  mount();
  const pending = filesApi.deleteFiles(['1', '2', '2']);
  await dialog();
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  await expect(pending).resolves.toBeUndefined();
  expect(removal).toHaveBeenCalledWith({ fileIds: ['1', '2'] });
  // Never a second delete: a share that came back must not lose a file to the confirmation.
  expect(calls()).toEqual(['delete_files', 'remove_unreachable_files']);
});

it('keeps the refusal when every file is back by the time of the confirmation', async () => {
  backend({ delete_file: () => { throw offline; }, remove_unreachable_files: () => ({ fileIds: [] }) });
  mount();
  const pending = filesApi.deleteFile('7');
  await dialog();
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  await expect(pending).rejects.toBe(offline);
  expect(calls()).toEqual(['delete_file', 'remove_unreachable_files']);
});

it('does not ask for other failures or when no dialog can ask', async () => {
  const locked = { message: 'Permission denied (os error 13)', expected: false };
  backend({ delete_file: () => { throw locked; } });
  mount();
  await expect(filesApi.deleteFile('7')).rejects.toBe(locked);
  expect(screen.queryByRole('dialog')).toBeNull();
  cleanup();
  backend({ delete_file: () => { throw offline; } });
  await expect(filesApi.deleteFile('7')).rejects.toBe(offline);
  expect(calls()).toEqual(['delete_file', 'delete_file']);
});

it('offers the same for the models of a folder that cannot be reached', async () => {
  const failed = [
    { fileId: '4', path: '/nas/Modelle/Teil/a.stl', reason: 'storageOffline' },
    { fileId: '5', path: '/lokal/b.stl', reason: 'Permission denied (os error 13)' },
  ];
  const result = { trashedModelCount: 1, trashedFileIds: ['3'], failed, removedFolderCount: 0, keptOnDisk: [] };
  backend({ trash_folder: () => result, remove_unreachable_files: () => ({ fileIds: ['4'] }) });
  mount();
  const pending = trashFolder('9');
  expect(await dialog()).toHaveTextContent('/nas/Modelle/Teil');
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  // A model is left (locked file), so the folder is not run a second time.
  await expect(pending).resolves.toEqual({ ...result, trashedModelCount: 2, trashedFileIds: ['3', '4'], failed: [failed[1]] });
  expect(calls()).toEqual(['trash_folder', 'remove_unreachable_files']);
});

it('takes only the folder rows once all its models are gone, and leaves a declined folder alone', async () => {
  const first = { trashedModelCount: 0, trashedFileIds: [], failed: [{ fileId: '4', path: 'C:\\Modelle\\a.stl', reason: 'catalogRootNotMounted' }], removedFolderCount: 0, keptOnDisk: ['C:\\Modelle'] };
  const second = { trashedModelCount: 0, trashedFileIds: [], failed: [], removedFolderCount: 1, keptOnDisk: [] };
  const runs = vi.fn().mockReturnValueOnce(first).mockReturnValueOnce(second).mockReturnValueOnce(first);
  backend({ trash_folder: runs, remove_unreachable_files: () => ({ fileIds: ['4'] }) });
  mount();
  const pending = trashFolder('9');
  expect(await dialog()).toHaveTextContent('C:\\Modelle');
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  await expect(pending).resolves.toEqual({ trashedModelCount: 1, trashedFileIds: ['4'], failed: [], removedFolderCount: 1, keptOnDisk: [] });
  // The run after the confirmation must not trash a model: one added meanwhile was never confirmed.
  expect(runs.mock.calls.map(call => call[0])).toEqual([{ folderId: '9' }, { folderId: '9', rowsOnly: true }]);
  const declined = trashFolder('9');
  fireEvent.click(await screen.findByRole('button', { name: de.cancel }));
  await expect(declined).resolves.toEqual(first);
  expect(calls()).toEqual(['trash_folder', 'remove_unreachable_files', 'trash_folder', 'trash_folder']);
});

it('has the question in all four languages', () => {
  for (const language of [de, en, es, fr]) {
    expect(language.unreachableRemoveFolder).toContain('{folder}');
    for (const key of ['unreachableRemoveTitle', 'unreachableRemoveStorage', 'unreachableRemoveHint'] as const) expect(language[key]).not.toBe('');
  }
  expect(new Set([de, en, es, fr].map(language => language.unreachableRemoveHint)).size).toBe(4);
});
