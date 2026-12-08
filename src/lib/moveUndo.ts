import type { MoveFileResult } from './api/folders';
import type { FolderMoveBlock } from './folderTree';
import type { AppError } from './errors';

/** Older steps are dropped: the list lives in memory only and should stay small. */
export const MAX_UNDO_STEPS = 20;

export type UndoStep =
  | { kind: 'moveFiles'; items: { fileId: string; fromFolderId: string }[] }
  | { kind: 'moveFolder'; folderId: string; name: string; fromParentId: string }
  | { kind: 'renameFolder'; folderId: string; oldName: string; newName: string }
  /** Models that went to the app trash together; the undo brings exactly these back. */
  | { kind: 'trashFiles'; fileIds: string[] };

export function pushUndoStep(stack: readonly UndoStep[], step: UndoStep): UndoStep[] {
  return [...stack, step].slice(-MAX_UNDO_STEPS);
}

export interface MoveSummary {
  moved: number;
  skippedNameExists: number;
  skippedAlreadyThere: number;
  failed: number;
  /** Reason code of the first failed file, shown so a single failure is not a bare number. */
  firstFailReason?: string;
}

export function summarizeMoveResults(results: readonly MoveFileResult[]): MoveSummary {
  const summary: MoveSummary = { moved: 0, skippedNameExists: 0, skippedAlreadyThere: 0, failed: 0 };
  for (const result of results) {
    if (result.status === 'moved') summary.moved++;
    else if (result.status === 'skipped') {
      if (result.reason === 'already_there') summary.skippedAlreadyThere++;
      else summary.skippedNameExists++;
    } else {
      summary.failed++;
      summary.firstFailReason ??= result.reason;
    }
  }
  return summary;
}

/**
 * Only files whose old folder is known can be put back. A file that had no
 * folder is left out of the undo step on purpose: guessing a place for it
 * would move it somewhere the user never had it.
 */
export function undoItemsFromResults(results: readonly MoveFileResult[]): { fileId: string; fromFolderId: string }[] {
  return results.flatMap((result) =>
    result.status === 'moved' && result.fromFolderId ? [{ fileId: result.id, fromFolderId: result.fromFolderId }] : []);
}

export function groupByOldFolder(items: readonly { fileId: string; fromFolderId: string }[]): Map<string, string[]> {
  const groups = new Map<string, string[]>();
  for (const item of items) groups.set(item.fromFolderId, [...(groups.get(item.fromFolderId) ?? []), item.fileId]);
  return groups;
}

export interface MoveBatchInfo {
  /** Names of (at most) the first two files that were moved, or requested when none moved. */
  names: string[];
  total: number;
  summary: MoveSummary;
}

/** One model of a batch restore, as `restore_files` reports it. */
export interface RestoreFileResult {
  id: string;
  /** "renamed": back in its folder under a new name, because the old name is taken there. */
  status: 'restored' | 'renamed' | 'failed';
  /** A reason code of the reason table, or (web) the server's refusal as text. */
  reason?: string;
  companionsKeptInTrash?: number;
}

export function restoreOutcome(results: readonly RestoreFileResult[], total: number): UndoOutcome {
  const back = results.filter((result) => result.status !== 'failed');
  return {
    kind: 'restore', ok: back.length === total, count: back.length, total,
    renamed: back.filter((result) => result.status === 'renamed').length,
    companionsKept: back.reduce((sum, result) => sum + (result.companionsKeptInTrash ?? 0), 0),
    reason: results.find((result) => result.status === 'failed')?.reason,
    ...(back.length < results.length && { failed: results.filter((result) => result.status === 'failed').map((result) => ({ id: result.id, reason: result.reason })) }),
  };
}

export interface UndoOutcome {
  /** "restore": models brought back from the trash (undo of a delete, or "Restore all"). */
  kind: 'files' | 'folderMove' | 'rename' | 'restore';
  ok: boolean;
  /** Files put back (kind "files") or brought back from the trash (kind "restore"). */
  count?: number;
  total?: number;
  /** Of `count`: back under a new name because the old one is taken (kind "restore"). */
  renamed?: number;
  /** "Restore all" in the trash: the notice then speaks of restoring, not of undoing (kind "restore"). */
  fromTrashView?: boolean;
  /** Companion files that stayed in the trash although their model came back (kind "restore"). */
  companionsKept?: number;
  /** Folder name for folder steps; for a rename the name before the undo. */
  name?: string;
  /** For a rename: the name restored by the undo. */
  restoredName?: string;
  /** Models that stayed in the trash (kind "restore"), each with its backend reason code. */
  failed?: { id: string; reason?: string }[];
  /** A backend reason code, shown through the reason table. */
  reason?: string;
  /** The error of a failed call, kept structured so the toast translates it. */
  failure?: AppError;
}

export interface MoveToastState {
  from: string;
  to: string;
  error?: boolean;
  /** The error of a failed action; replaces `to` and decides whether "Report problem" is offered. */
  failure?: AppError;
  collection?: 'added' | 'already';
  blocked?: FolderMoveBlock;
  batch?: MoveBatchInfo;
  /** Models were moved to the app trash; replaces the "from → to" line. `removed`: they were only removed from the catalog (their files stay on disk). */
  trashed?: { count: number; removed?: boolean };
  undo?: UndoOutcome;
  /** An undo step was recorded for this action, so the toast offers it. */
  canUndo?: boolean;
}
