import { invoke } from '../transport';

export interface DiskEntry { path: string; relativePath: string; root: string; id: string | null }
export interface DiskRename {
  id: string; oldPath: string; oldRelativePath: string; oldRoot: string;
  newPath: string; newRelativePath: string; root: string;
}
/** A catalog folder whose directory is gone from disk; `modelCount` includes subfolders, not the trash. */
export interface DiskFolderEntry { id: string; path: string; relativePath: string; root: string; modelCount: number }
export interface DiskDuplicate extends DiskEntry { duplicateOfName: string; duplicateOfPath: string }
/**
 * A catalog folder (or the directory of loose models) the scan could not compare; the others were compared.
 * `deleted`: gone while its parent folder is there, so removing its catalog entries is a plain choice.
 * `unreachable` / `empty`: maybe only not connected, so removal needs `modelCount` confirmed.
 */
export interface DiskUnavailableRoot { path: string; kind: 'deleted' | 'unreachable' | 'empty'; modelCount: number }
export interface DiskScan {
  newFolders: DiskEntry[];
  newFiles: DiskEntry[];
  renamedFiles: DiskRename[];
  duplicateFiles: DiskDuplicate[];
  missingFiles: DiskEntry[];
  missingFolders: DiskFolderEntry[];
  unreachableRoots: string[];
  /** The roots in `unreachableRoots` with what the scan could tell about them. */
  unavailableRoots?: DiskUnavailableRoot[];
  skippedPaths: string[];
  /** Files on disk that are not offered as new only because their path is held by a trash row. */
  trashBlockedCount: number;
  /** New files left out because the user declined them as copies earlier and nothing changed since. */
  knownCopyCount: number;
}
export interface DiskFailedPath { path: string; reason: string }
export interface DiskApplied {
  fileIds: string[]; folderIds: string[]; renamedIds: string[]; renamedCount: number; removedCount: number; failedPaths: DiskFailedPath[];
  /** Copies remembered by this run, and all remembered copies afterwards. */
  notedCopyCount: number; knownCopyCount: number;
  /** Unavailable roots whose catalog entries were removed, and those left as they were. */
  removedRoots?: string[]; skippedRoots?: string[];
}
/** What the user ticked: paths of new files/copies, ids of renamed rows and unavailable roots to remove (already confirmed where needed). */
export interface DiskPicked { paths: ReadonlySet<string>; renameIds: ReadonlySet<string>; removeRoots?: ReadonlySet<string> }
export const scanCatalogDisk = () => invoke<DiskScan>('scan_catalog_disk');
export const applyCatalogDiskSync = (scan: DiskScan, removeMissing: boolean, picked: DiskPicked) => invoke<DiskApplied>('apply_catalog_disk_sync', {
  selection: {
    // Folders are created for the files below them; one is sent only when a ticked file lies in it.
    newPaths: [
      ...scan.newFolders.filter(e => [...picked.paths].some(p => p.startsWith(e.path) && /[\\/]/.test(p.charAt(e.path.length)))).map(e => e.path),
      ...[...scan.newFiles, ...scan.duplicateFiles].filter(e => picked.paths.has(e.path)).map(e => e.path),
    ],
    missingIds: scan.missingFiles.flatMap(e => e.id ? [e.id] : []),
    removeMissing,
    renames: scan.renamedFiles.filter(r => picked.renameIds.has(r.id)).map(r => ({ id: r.id, newPath: r.newPath })),
    // A root that may only be disconnected goes only with its model count, which the backend checks against its own scan.
    ...(picked.removeRoots?.size ? { removeRoots: (scan.unavailableRoots ?? []).filter(r => picked.removeRoots?.has(r.path)).map(r => r.kind === 'deleted' ? { path: r.path } : { path: r.path, confirmedModels: r.modelCount }) } : {}),
    // Copies left unticked are remembered by the backend so the next sync does not offer them again.
    ...(declinedCopies(scan, picked).length > 0 ? { declinedCopies: declinedCopies(scan, picked) } : {}),
  },
});
/** The copies of present models the user did not tick. */
export const declinedCopies = (scan: DiskScan, picked: DiskPicked) => scan.duplicateFiles.filter(e => !picked.paths.has(e.path)).map(e => e.path);

/** A remembered copy: `relativePath` is below its catalog folder, `copyOfName` the model it duplicates (if still there). */
export interface KnownCopy { path: string; relativePath: string; copyOfName: string | null }
/** The first entries of the list; `total` is the real number. */
export interface KnownCopyList { total: number; items: KnownCopy[] }
export const countKnownCopies = () => invoke<number>('count_known_copies');
export const listKnownCopies = () => invoke<KnownCopyList>('list_known_copies');
/** Forgets all remembered copies, so the next sync offers them again. Returns how many. */
export const resetKnownCopies = () => invoke<number>('reset_known_copies');

export const diskSyncErrorCodes = ['errStorageTimeout', 'diskSyncStale', 'diskSyncPathChanged', 'diskSyncRootUnreachable', 'diskSyncImportFailed', 'diskSyncFailed'] as const;
export type DiskSyncErrorCode = typeof diskSyncErrorCodes[number] | 'importLockedHint';
export interface DiskSyncError { code: DiskSyncErrorCode; paths: string[] }
export function diskSyncError(error: unknown): DiskSyncError {
  const value = error as { code?: unknown; message?: unknown; paths?: unknown } | null;
  const code = value?.code ?? value?.message ?? error;
  return {
    code: code === 'importActive' ? 'importLockedHint' : diskSyncErrorCodes.find(c => c === code) ?? 'diskSyncFailed',
    paths: Array.isArray(value?.paths) ? value.paths.filter((p): p is string => typeof p === 'string') : [],
  };
}

/** What the start sync did; `applied` is set only when the automatic take-over was on. */
export interface StartSyncResult {
  ran: boolean; busy: boolean;
  newFiles: number; renamed: number; missingFiles: number; missingFolders: number; duplicates: number; unreachableRoots: number;
  applied: { added: number; renamed: number; failed: number } | null;
  /** Web only: the server runs the check once after its start in the background. */
  state?: 'off' | 'running' | 'done' | 'skipped';
}
export const runStartSync = () => invoke<StartSyncResult>('run_start_sync');
export const getSyncOnStart = () => invoke<boolean>('get_sync_on_start');
export const setSyncOnStart = (enabled: boolean) => invoke<void>('set_sync_on_start', { enabled });
export const getSyncAutoAdd = () => invoke<boolean>('get_sync_auto_add');
export const setSyncAutoAdd = (enabled: boolean) => invoke<void>('set_sync_auto_add', { enabled });

// The sync dialog lives in the header; other parts of the app ask for it through this event
// instead of owning a second copy of the dialog.
const DISK_SYNC_REQUEST_EVENT = 'catalog-disk-sync-request';
export const requestDiskSync = () => document.dispatchEvent(new Event(DISK_SYNC_REQUEST_EVENT));
export const onDiskSyncRequest = (handler: () => void) => {
  document.addEventListener(DISK_SYNC_REQUEST_EVENT, handler);
  return () => document.removeEventListener(DISK_SYNC_REQUEST_EVENT, handler);
};

// Web: read-only comparison of the catalog with the disk. Paths are relative to a configured folder, `root` indexes `roots`.
/** An entry the server could not check reliably (drive gone, link on the way, read error). Display only. */
export interface DiskUnclearEntry { root?: number; relativePath: string; reason: 'unreachable' | 'link' | 'read' | string }
export type DiskReportRootStatus = 'ok' | 'unreachable' | 'empty';
export interface DiskReport {
  roots: { name: string; status: DiskReportRootStatus; mostlyMissing: boolean }[];
  missingModels: { id: string; root: number; relativePath: string }[];
  newFiles: { root: number; relativePath: string }[];
  danglingCompanions: { id: string; fileId: string; name: string; root: number; relativePath: string; reason: 'missing' | 'notFile' }[];
  /** Not sent by every server version. */
  unclear?: DiskUnclearEntry[];
  /** Folders the server verified gone as a whole, with the ids of their listed missing models. Not sent by every server version, and left out when empty. */
  missingFolders?: { relativePath: string; root: number; models: string[] }[];
  modelsOutsideRoots: number;
  companionsOutsideRoots: number;
  scannedEntries: number;
  truncated: boolean;
  truncatedBy: ('items' | 'entries' | 'time')[];
}
export const diskSyncReport = () => invoke<DiskReport>('disk_sync_report');

// Web: applying the report in blocks. The server keeps a plan per session; the client only holds its token.
export const diskSkipReasons = ['changed', 'exists_again', 'already_in_catalog', 'root_unavailable', 'outside', 'invalid', 'too_large', 'step_unavailable', 'has_companions', 'not_a_file', 'unclear', 'protected', 'failed'] as const;
export type DiskSkipReason = typeof diskSkipReasons[number];
export type DiskRowKind = 'import' | 'removeModel' | 'removeCompanion';
/** What the user ticked: new files by folder index and relative path, models and companion entries by id. */
export interface DiskSyncSelection {
  newFiles: { root: number; relativePath: string }[];
  missingModels: string[];
  danglingCompanions: string[];
}
export interface DiskSyncCounts { import: number; removeModels: number; removeCompanions: number }
/** A row the server left out of the plan or did not apply; `reason` is one of `diskSkipReasons` (an unknown code is shown as `failed`). */
export interface DiskSyncSkip { kind: DiskRowKind; key: string; reason: string }
export interface DiskSyncPreview {
  /** Empty when nothing is left to apply. */
  token: string;
  expiresIn: number;
  counts: DiskSyncCounts;
  skipped: DiskSyncSkip[];
  mostlyMissingRoots: string[];
  removes: boolean;
}
export interface DiskBlockResult { kind: DiskRowKind; key: string; ok: boolean; fileId?: string; reason?: string }
export interface DiskBlock {
  seq: number;
  results: DiskBlockResult[];
  done: number; total: number; remaining: number;
  counts: { imported: number; removedModels: number; removedCompanions: number; skipped: number };
  stopped: 'maintenance' | 'session' | 'deadline' | null;
}
export const diskSyncPreview = (selection: DiskSyncSelection) => invoke<DiskSyncPreview>('disk_sync_preview', { ...selection });
export const diskSyncApplyStart = (token: string, confirmRemoval: boolean, password?: string) => invoke<{ total: number; remaining: number }>('disk_sync_apply_start', { token, confirmRemoval, ...(password === undefined ? {} : { password }) });
/** From this many removed entries (disk comparison or one catalog removal) the web server asks for the password (mirror of `REMOVAL_PASSWORD_FROM` in fileops.rs). */
export const REMOVAL_PASSWORD_FROM = 50;
export const diskSyncApplyBlock = (token: string, seq: number) => invoke<DiskBlock>('disk_sync_apply_block', { token, seq });
