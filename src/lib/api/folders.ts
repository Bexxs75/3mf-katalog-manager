import { toAppError } from '../errors';
import { legacyCodeKey } from '../errorMessage';
import errorCodes from '../errorCodes.json';
import { isReadOnly } from '../readOnly';
import { fileOp, fileOpsBatch, trashFolderWeb } from '../fileOps';
import { invoke } from '../transport';
import { isUnreachableRefusal, offerUnreachableRemoval } from '../unreachableRemoval';
import type { Folder, FolderTrashResult, FolderTrashSummary } from '../../types';

export function listFolders() {
  // The database sorts by byte value, which puts "_" and umlauts after "Z" (#265).
  return invoke<Folder[]>('list_folders').then(folders => folders.sort((a, b) => a.name.localeCompare(b.name)));
}
export function createFolder(parentId: string | null, name: string) {
  if (isReadOnly()) {
    if (!parentId) return Promise.reject(new Error('A parent folder is required.'));
    return fileOp('create_folder', { parentId, name });
  }
  return invoke<Folder | null>('create_folder', { parentId, name }).catch((reason: unknown) => {
    const error = toAppError(reason);
    if (!errorCodes.registered.includes(error.message) && !legacyCodeKey(error.message)) {
      console.error('[folders] creating failed:', reason);
      throw { message: 'folderCreateFailed', expected: false };
    }
    throw reason;
  });
}
export function moveFileToFolder(fileId: string, folderId: string) {
  if (isReadOnly()) return fileOpsBatch('move_files_to_folder', [fileId], { folderId });
  return invoke('move_file_to_folder', { fileId, folderId });
}
// Per-file outcome of a batch move. `reason` is a stable code: skipped ->
// name_exists | already_there; failed -> invalid_id | not_found | in_trash |
// source_missing | sensitive_path | error. `fromFolderId`/`fromPath` are only
// set for "moved" (undo = another call with the old folder per file; a file that
// had no folder cannot be restored by it).
export interface MoveFileResult {
  id: string;
  status: 'moved' | 'skipped' | 'failed';
  reason?: string;
  fromFolderId?: string;
  fromPath?: string;
}
export function moveFilesToFolder(fileIds: string[], folderId: string) {
  return invoke<MoveFileResult[]>('move_files_to_folder', { fileIds, folderId });
}
// Web build: the server answers with plain per-file results; fileOpsBatch turns failures into errors.
export function moveFilesToFolderWeb(fileIds: string[], folderId: string) {
  return fileOpsBatch('move_files_to_folder', fileIds, { folderId });
}
export function moveFolder(folderId: string, newParentId: string) {
  if (isReadOnly()) return fileOp('move_folder', { folderId, newParentId });
  return invoke('move_folder', { folderId, newParentId });
}
export function renameFolder(folderId: string, name: string) {
  return isReadOnly() ? fileOp('rename_folder', { folderId, name }) : invoke('rename_folder', { folderId, name });
}
export function folderTrashSummary(folderId: string) {
  return invoke<FolderTrashSummary>('folder_trash_summary', { folderId });
}
export async function trashFolder(folderId: string, onProgress?: (done: number, total: number) => void): Promise<FolderTrashResult> {
  const run = () => isReadOnly() ? trashFolderWeb(folderId, onProgress) : invoke<FolderTrashResult>('trash_folder', { folderId });
  const result = await run();
  // Models of an unreachable folder stay behind; after the confirmation they leave the catalog only.
  const refused = (result?.failed ?? []).filter(failure => isUnreachableRefusal(failure.reason));
  if (!refused.length) return result;
  const folder = refused[0].path.replace(/[\\/][^\\/]*$/, '') || null;
  const removed = new Set(await offerUnreachableRemoval(refused.map(failure => failure.fileId), folder));
  if (!removed.size) return result;
  const merged = { ...result, trashedModelCount: result.trashedModelCount + removed.size, trashedFileIds: [...(result.trashedFileIds ?? []), ...removed], failed: result.failed.filter(failure => !removed.has(failure.fileId)) };
  // The desktop keeps a folder's rows while a model is left in it; with all models gone a second call takes them.
  // Rows only: a model that came into the folder while the question was open was never confirmed and stays.
  if (isReadOnly() || merged.failed.length) return merged;
  const rest = await invoke<FolderTrashResult>('trash_folder', { folderId, rowsOnly: true });
  return { ...merged, removedFolderCount: merged.removedFolderCount + rest.removedFolderCount, keptOnDisk: rest.keptOnDisk };
}
