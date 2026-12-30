import { invoke } from '../transport';
import { companionFileOp } from '../fileOps';
import { isReadOnly } from '../readOnly';
import { getSnapshot } from '../webSession';
export { uploadCompanion as uploadWebCompanion, COMPANION_ACCEPT, isAllowedCompanionName, companionSizeProblem } from '../companionUpload';
import type { Companion, CompanionOpenInfo, WebCompanion } from '../../types';

// Limits mirrored from the backend, for hints in the UI. The backend enforces them.
const DESKTOP_MAX_COMPANION_BYTES = 50 * 1024 * 1024;
// The web server announces its own, configurable limit with the session.
export const maxCompanionBytes = (): number => (isReadOnly() ? getSnapshot().companionMaxBytes ?? DESKTOP_MAX_COMPANION_BYTES : DESKTOP_MAX_COMPANION_BYTES);
export const MAX_COMPANIONS_PER_MODEL = 100;

// All companions of a model, trashed ones included (they carry `deletedAt`).
export function listCompanions(fileId: string) {
  return invoke<Companion[]>('list_companions', { fileId });
}
// File dialog for companions; the picked paths are what add_companion accepts next.
export function pickCompanionFiles() {
  return invoke<string[]>('pick_companion_files');
}
// Copies a file the user picked (or dropped on the window) into the model's companion folder.
export function addCompanion(fileId: string, sourcePath: string) {
  return invoke<Companion>('add_companion', { fileId, sourcePath });
}
// Moves the companion into the app trash.
export function removeCompanion(companionId: string) {
  return invoke<void>('remove_companion', { companionId });
}
export function restoreCompanion(companionId: string) {
  return invoke<Companion>('restore_companion', { companionId });
}
// Path and kind, only for companions that still pass the checks for an allowed type.
export function companionOpenInfo(companionId: string) {
  return invoke<CompanionOpenInfo>('companion_open_info', { companionId });
}
// Opens the companion with the system's default program (by id, never by path).
export function openCompanion(companionId: string) {
  return invoke<void>('open_companion', { companionId });
}
// Shows the companion in the system's file manager (by id, never by path); starts no program on the file.
export function revealCompanion(companionId: string) {
  return invoke<void>('reveal_companion', { companionId });
}
// A size-capped picture, or null when the CAD file has no usable preview.
export function companionImageData(companionId: string) {
  return invoke<string | null>('companion_image_data', { companionId });
}

// Web build only (read only): the live companions of a model, without server paths.
export function listWebCompanions(fileId: string, includeRemoved = false) {
  return invoke<WebCompanion[]>('list_companions', includeRemoved ? { fileId, includeRemoved: true } : { fileId });
}
// Web build: remove one companion into the server trash, and bring it back. Both are safe to repeat.
export function removeWebCompanion(companionId: string) {
  return companionFileOp('remove_companion', companionId);
}
export function restoreWebCompanion(companionId: string) {
  return companionFileOp('restore_companion', companionId);
}
// Same-origin download link; the browser sends the session cookie and saves it as an attachment.
export function companionDownloadUrl(companionId: string) {
  return `/api/companions/${encodeURIComponent(companionId)}/download`;
}
