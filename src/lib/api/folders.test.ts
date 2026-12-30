import { describe, expect, it, vi, beforeEach } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import * as foldersApi from './folders';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
beforeEach(() => { vi.mocked(invoke).mockReset(); });

describe('folders api', () => {
  it('listFolders', async () => {
    vi.mocked(invoke).mockResolvedValue([]);
    await foldersApi.listFolders();
    expect(invoke).toHaveBeenCalledWith('list_folders');
  });
  it('listFolders sorts by language, so "_" comes first (#265)', async () => {
    vi.mocked(invoke).mockResolvedValue(['Zahnrad', 'apfel', '_Neu', 'Übrig'].map(name => ({ name })));
    expect((await foldersApi.listFolders()).map(f => f.name)).toEqual(['_Neu', 'apfel', 'Übrig', 'Zahnrad']);
  });
  it('createFolder', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);
    await foldersApi.createFolder('p1', 'New');
    expect(invoke).toHaveBeenCalledWith('create_folder', { parentId: 'p1', name: 'New' });
  });
  it('moveFileToFolder', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);
    await foldersApi.moveFileToFolder('f1', 'folder1');
    expect(invoke).toHaveBeenCalledWith('move_file_to_folder', { fileId: 'f1', folderId: 'folder1' });
  });
  it('moveFilesToFolder', async () => {
    vi.mocked(invoke).mockResolvedValue([]);
    await foldersApi.moveFilesToFolder(['f1', 'f2'], 'folder1');
    expect(invoke).toHaveBeenCalledWith('move_files_to_folder', { fileIds: ['f1', 'f2'], folderId: 'folder1' });
  });
  it('moveFolder', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);
    await foldersApi.moveFolder('folder1', 'folder2');
    expect(invoke).toHaveBeenCalledWith('move_folder', { folderId: 'folder1', newParentId: 'folder2' });
  });
  it('renameFolder', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);
    await foldersApi.renameFolder('folder1', 'New name');
    expect(invoke).toHaveBeenCalledWith('rename_folder', { folderId: 'folder1', name: 'New name' });
  });

  it('folderTrashSummary calls folder_trash_summary', async () => {
    await foldersApi.folderTrashSummary('folder1');
    expect(invoke).toHaveBeenCalledWith('folder_trash_summary', { folderId: 'folder1' });
  });

  it('trashFolder calls trash_folder', async () => {
    await foldersApi.trashFolder('folder1');
    expect(invoke).toHaveBeenCalledWith('trash_folder', { folderId: 'folder1' });
  });
});
