import { invoke } from '../transport';
import { deleteOrOfferRemoval } from '../unreachableRemoval';
import type { ModelFile, ModelFileSummary, ModelImages, PlateOverview } from '../../types';
import type { RestoreFileResult } from '../moveUndo';

// Slim catalog overview, see ModelFileSummary.
export function listFileSummaries() {
  return invoke<ModelFileSummary[]>('list_file_summaries');
}
export function listFileImages(ids: string[]) {
  return invoke<ModelImages[]>('list_file_images', { ids });
}
// All file-tag mappings in one query (the summaries contain no tags).
export function listAllFileTags() {
  return invoke<Record<string, string[]>>('list_all_file_tags');
}
// Load full model data; the detail page calls this with [id].
export function listFilesByIds(ids: string[]) {
  return invoke<ModelFile[]>('list_files_by_ids', { ids });
}
// Objects and preview pictures per plate, read from the file on demand (the plate overview dialog).
export function readPlateOverview(fileId: string, withPreviews: boolean) {
  return invoke<PlateOverview>('read_plate_overview', { fileId, withPreviews });
}
export function listTrash() {
  return invoke<ModelFile[]>('list_trash');
}
export function markFileViewed(fileId: string) {
  return invoke('mark_file_viewed', { fileId });
}
export function renameFile(fileId: string, name: string) {
  return invoke<void>('rename_file', { fileId, name });
}
export type DateRenameSource = 'modified' | 'imported';
export type DateRenameStatus =
  | 'rename' | 'skip_has_prefix' | 'skip_conflict' | 'skip_missing' | 'skip_trash'
  | 'skip_too_long' | 'skip_external' | 'skip_no_date' | 'skip_invalid';
export interface DateRenamePreview { id: string; oldName: string; newName: string; status: DateRenameStatus }
export interface DateRenameResult { id: string; status: 'renamed' | 'failed'; reason?: string }
// Mirrors the backend limit per call (the web server takes 200 per request).
export const DATE_RENAME_MAX_ITEMS = import.meta.env.VITE_TARGET === 'web' ? 200 : 5000;
export function previewDateRename(fileIds: string[], dateSource: DateRenameSource) {
  return invoke<DateRenamePreview[]>('preview_date_rename', { fileIds, dateSource });
}
export function applyDateRename(items: { id: string; newName: string }[]) {
  return invoke<DateRenameResult[]>('apply_date_rename', { items });
}
// A delete refused because the folder is unreachable offers the confirmed catalog-only removal.
export function deleteFile(fileId: string) {
  return deleteOrOfferRemoval([fileId], () => invoke('delete_file', { fileId }));
}
export function deleteFiles(fileIds: string[]) {
  return deleteOrOfferRemoval(fileIds, () => invoke('delete_files', { fileIds }));
}
export function restoreFile(fileId: string) {
  return invoke('restore_file', { fileId });
}
// Desktop only: several models in one call, one result each. The web restores one by one (restoreFilesWeb).
export function restoreFiles(fileIds: string[]) {
  return invoke<RestoreFileResult[]>('restore_files', { fileIds });
}
export function deleteFilePermanently(fileId: string) {
  return invoke('delete_file_permanently', { fileId });
}
export function emptyTrash() {
  return invoke('empty_trash');
}
export function addTag(fileId: string, tag: string) {
  return invoke('add_tag', { fileId, tag });
}
export function renameTag(source: string, name: string) {
  return invoke<number>('rename_tag', { source, name });
}
export function mergeTags(source: string, target: string) {
  return invoke<number>('merge_tags', { source, target });
}
export function removeTag(fileId: string, tag: string) {
  return invoke('remove_tag', { fileId, tag });
}
export function setPrintStatus(fileId: string, status: 'printed' | 'not_printed') {
  return invoke('set_print_status', { fileId, status });
}
export function setFavorite(fileId: string, favorite: boolean) {
  return invoke('set_favorite', { fileId, favorite });
}
export function addToQueue(fileId: string) {
  return invoke<number>('add_to_queue', { fileId });
}
export function removeFromQueue(fileId: string) {
  return invoke('remove_from_queue', { fileId });
}
export function reorderQueue(updates: { fileId: string; position: number }[]) {
  return invoke('reorder_queue', { updates });
}
export function uploadCustomImage(fileId: string) {
  return invoke<string | null>('upload_custom_image', { fileId });
}
export function setCustomImage(fileId: string, imageBase64: string) {
  return invoke('set_custom_image', { fileId, imageBase64 });
}
export function setRenderSnapshot(fileId: string, imageBase64: string) {
  return invoke('set_render_snapshot', { fileId, imageBase64 });
}
/** Opens the source link in the default browser; desktop only. */
export function openSourceUrl(url: string) {
  return invoke<void>('open_source_url', { url });
}

export function setSourceUrl(fileId: string, url: string | null) {
  return invoke('set_source_url', { fileId, url });
}
// `lean` (desktop only) asks for an answer without the three image fields, for bulk reads that
// patch the list. The web server rejects unknown arguments, so the web build never sends it.
export function rescanFileMetadata(fileId: string, lean?: boolean) {
  const sendLean = lean !== undefined && import.meta.env.VITE_TARGET !== 'web';
  return invoke<ModelFile>('rescan_file_metadata', sendLean ? { fileId, lean } : { fileId });
}

export function setLicense(fileIds: string[], license: string | null): Promise<void> {
  return invoke('set_license', { fileIds, license });
}

export function setCreator(fileIds: string[], creator: string | null): Promise<void> {
  return invoke('set_creator', { fileIds, creator });
}
