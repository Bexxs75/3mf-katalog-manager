import { displayName } from '../lib/displayName';
import { useT, useFormatCount } from '../i18n/LanguageContext';
import { isMacPlatform } from '../lib/keyboardGuard';
import type { MoveBatchInfo, UndoOutcome } from '../lib/moveUndo';
import { Icon } from './Icon';
import { useEffect } from 'react';
import type { FolderMoveBlock } from '../lib/folderTree';
import { ReportProblemLink } from '../diagnostics/ReportProblemLink';
import { useFormatError } from '../diagnostics/useFormatError';
import type { AppError } from '../lib/errors';

const BLOCKED_MESSAGES: Record<FolderMoveBlock, 'folderMoveCatalogRoot' | 'folderMoveSelf' | 'folderMoveDescendant' | 'folderMoveAlreadyThere' | 'folderMoveNameTaken'> = {
  catalogRoot: 'folderMoveCatalogRoot',
  self: 'folderMoveSelf',
  descendant: 'folderMoveDescendant',
  alreadyThere: 'folderMoveAlreadyThere',
  nameTaken: 'folderMoveNameTaken',
};

// Errors carry long backend messages the user has to read in full, so they stay
// longer than the short success confirmations.
const SUCCESS_DURATION_MS = 3000;
const ERROR_DURATION_MS = 8000;
// Long enough to find the button, read the hint and decide.
const UNDO_DURATION_MS = 15000;

export type ReasonKey = 'errStorageFull' | 'errStorageOffline' | 'moveReasonSourceMissing' | 'moveReasonFolderMissing' | 'moveReasonGone' | 'moveReasonSensitive' | 'moveReasonAlreadyThere' | 'moveReasonError' | 'moveReasonCode' | 'moveReasonRootNotMounted' | 'undoReasonNameExists' | 'undoReasonNotInTrash';
export const REASONS: Record<string, ReasonKey> = {
  storageFull: 'errStorageFull',
  storageOffline: 'errStorageOffline',
  source_missing: 'moveReasonSourceMissing',
  target_missing: 'moveReasonFolderMissing',
  invalid_id: 'moveReasonGone',
  not_found: 'moveReasonGone',
  in_trash: 'moveReasonGone',
  sensitive_path: 'moveReasonSensitive',
  folder_not_found: 'moveReasonFolderMissing',
  already_there: 'moveReasonAlreadyThere',
  catalogRootNotMounted: 'moveReasonRootNotMounted',
  error: 'moveReasonError',
  name_exists: 'undoReasonNameExists',
  not_in_trash: 'undoReasonNotInTrash',
};
export function moveReasonText(t: ReturnType<typeof useT>, reason?: string, restoring = false) {
  if (!reason) return t('moveReasonError');
  if (restoring && reason === 'source_missing') return t('restoreReasonSourceMissing');
  const key = Object.prototype.hasOwnProperty.call(REASONS, reason) ? REASONS[reason] : 'moveReasonCode';
  return t(key).replace('{reason}', () => displayName(reason));
}

const baseName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

interface Props {
  from: string;
  to: string;
  collection?: 'added' | 'already';
  error?: boolean;
  /** A folder drop that was refused before reaching the backend; replaces `to` with a translated reason. */
  blocked?: FolderMoveBlock;
  /** Only meaningful together with `error`: offers "Report problem" for an unexpected error. */
  unexpected?: boolean;
  /** The structured error of a failed action; shown in the chosen language instead of `to`. */
  failure?: AppError;
  /** Result of moving files (one or many), replaces the plain "from → to" line. */
  batch?: MoveBatchInfo;
  /** Models were moved to the app trash; replaces the plain "from → to" line. `removed`: only removed from the catalog. */
  trashed?: { count: number; removed?: boolean };
  /** Result of an undo step. */
  undo?: UndoOutcome;
  /** Shows the "Undo" button; the undo itself is the caller's. */
  onUndo?: () => void;
  onDone: () => void;
}

/** The "Undo" button with its shortcut hint, shared by the toasts that can be undone. */
export function UndoControl({ onUndo }: { onUndo: () => void }) {
  const t = useT();
  const shortcut = `${isMacPlatform() ? 'Cmd' : t('keyboardCtrl')}+Z`;
  return (
    <>
      <button type="button" onClick={onUndo} aria-keyshortcuts={isMacPlatform() ? 'Meta+Z' : 'Control+Z'}
        className="flex-none ml-1 px-2 h-6 rounded-[3px] border border-current font-semibold cursor-pointer hover:bg-[var(--bg)] hover:text-[var(--ink)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)]">
        {t('undoButton')}
      </button>
      <kbd aria-hidden="true" className="flex-none opacity-70 font-medium tabular-nums text-caption">{shortcut}</kbd>
    </>
  );
}

/**
 * Short confirmation after a move by dragging or after creating a
 * folder; disappears after a few seconds (`onDone`), errors later. A new move restarts the
 * timer. With `error`, `to` carries the error message (no arrow, red accent).
 */
export function MoveToast({ from, to, error = false, unexpected = false, failure, collection, blocked, batch, trashed, undo, onUndo, onDone }: Props) {
  const t = useT();
  const formatCount = useFormatCount();
  const formatError = useFormatError();
  const failed = !!batch && batch.summary.failed > 0;
  // Partial failures and refused undo steps interrupt (alert); plain errors keep their long-standing status role.
  const alerting = failed || (!!undo && !undo.ok);
  const duration = onUndo ? UNDO_DURATION_MS : error || alerting ? ERROR_DURATION_MS : SUCCESS_DURATION_MS;
  useEffect(() => {
    const timer = setTimeout(onDone, duration);
    return () => clearTimeout(timer);
  }, [from, to, error, failure, collection, blocked, batch, trashed, undo, duration, onDone]);

  const reasonText = (reason?: string, failure?: AppError, restoring = false) => failure ? displayName(formatError(failure))
    // Web and rename refusals can already be full sentences.
    : reason && /\s/.test(reason) ? displayName(reason) : moveReasonText(t, reason, restoring);
  const withCount = (text: string, count: number) => formatCount({ one: text, other: text }, count);
  const fill = (text: string, values: Record<string, string>) =>
    text.replace(/\{(\w+)\}/g, (match, key: string) => values[key] ?? match);
  let message: string | null = null;
  let names: string | null = null;
  if (batch) {
    const { summary } = batch;
    const target = displayName(baseName(to));
    if (summary.moved > 0 && summary.skippedNameExists + summary.skippedAlreadyThere + summary.failed === 0) {
      message = fill(formatCount(t('moveBatchDone'), summary.moved), { names: displayName(batch.names[0] ?? ''), target });
    } else {
      const parts = [summary.moved > 0 ? withCount(t('moveBatchMoved'), summary.moved) : t('moveBatchNothing')];
      for (const [count, key] of [[summary.skippedNameExists, 'moveBatchSkippedExists'], [summary.skippedAlreadyThere, 'moveBatchSkippedThere'], [summary.failed, 'moveBatchFailed']] as const) {
        if (count > 0) parts.push(withCount(t(key), count));
      }
      message = `${parts.join(', ')}${summary.failed > 0 ? ` (${reasonText(summary.firstFailReason)})` : ''}.`;
    }
    if (batch.total > 1) names = `${batch.names.map(displayName).join(', ')}${batch.total > batch.names.length ? ', …' : ''}`;
  } else if (trashed) {
    message = `${formatCount(t(trashed.removed ? 'catalogRemovedDone' : 'trashFolderDone'), trashed.count)}.`;
  } else if (undo) {
    if (undo.kind === 'restore') {
      const done = undo.count ?? 0;
      // "Restore all" is no undo: its notice must not say "Undo" either.
      const partialKey = undo.fromTrashView ? 'restoreAllPartial' : 'undoRestorePartial';
      const failedKey = undo.fromTrashView ? 'restoreAllFailed' : 'undoFailed';
      const parts = [undo.ok ? formatCount(t('undoDoneRestore'), done)
        : done > 0
          ? fill(t(partialKey), { done: String(done), total: String(undo.total ?? 0), reason: reasonText(undo.reason, undo.failure, true) })
          : fill(t(failedKey), { reason: reasonText(undo.reason, undo.failure, true) })];
      // Said so nobody looks for the old name, or misses a picture that stayed behind.
      if (undo.renamed) parts.push(formatCount(t('undoRestoreRenamed'), undo.renamed));
      if (undo.companionsKept) parts.push(formatCount(t('undoRestoreCompanionsKept'), undo.companionsKept));
      message = parts.join(' ');
    } else if (undo.kind === 'files') {
      message = undo.ok ? formatCount(t('undoDoneFiles'), undo.count ?? 0)
        : (undo.count ?? 0) > 0
          ? fill(t('undoFilesPartial'), { done: String(undo.count), total: String(undo.total ?? 0), reason: reasonText(undo.reason, undo.failure) })
          : fill(t('undoFailed'), { reason: reasonText(undo.reason, undo.failure) });
    } else if (!undo.ok) {
      message = fill(t('undoFailed'), { reason: reasonText(undo.reason, undo.failure) });
    } else if (undo.kind === 'folderMove') {
      message = fill(t('undoDoneFolderMove'), { name: displayName(undo.name ?? '') });
    } else {
      message = fill(t('undoDoneRename'), { from: displayName(undo.name ?? ''), to: displayName(undo.restoredName ?? '') });
    }
  }
  const undoButton = onUndo && <UndoControl onUndo={onUndo} />;

  return (
    <div
      className={`fixed bottom-4 left-1/2 -translate-x-1/2 z-50 max-w-[min(90vw,420px)] px-4 py-2.5 rounded-[6px] border text-small font-medium shadow-[var(--shadow)] flex ${error ? 'items-start' : 'items-center'} gap-1.5 ${
        error
          ? 'border-red-400 bg-[var(--panel)] text-red-400'
          : failed
            ? 'border-red-400 bg-[var(--panel)] text-red-400'
            : 'border-[var(--line-strong)] bg-[var(--ink)] text-[var(--bg)]'
      }`}
      role={alerting ? 'alert' : 'status'}
    >
      {message ? (
        <>
          <div className="min-w-0 break-words">
            <span>{message}</span>
            {undo?.failure?.unexpected && <> <ReportProblemLink /></>}
            {names && <span className="block opacity-80 font-normal">{names}</span>}
          </div>
          {undoButton}
        </>
      ) : error ? (
        <>
          <span className="font-semibold flex-none mt-0.5"><Icon name="close" size={14} /></span>
          {/* Wraps instead of truncating: long paths without spaces break via break-words. */}
          <div className="min-w-0 break-words">
            <span className="font-semibold">{displayName(from)}:</span>{' '}
            <span className="opacity-90">{blocked ? t(BLOCKED_MESSAGES[blocked]) : failure ? displayName(formatError(failure)) : displayName(to)}</span>
            {(failure ? failure.unexpected : unexpected) && <> <ReportProblemLink /></>}
          </div>
        </>
      ) : collection ? (
        <span>{t(collection === 'added' ? 'collectionDropAdded' : 'collectionDropAlready').replace('{name}', () => displayName(from)).replace('{collection}', () => displayName(to))}</span>
      ) : (
        <>
          <span className="font-semibold overflow-hidden text-ellipsis whitespace-nowrap">{displayName(from)}</span>
          <span className="opacity-70 flex-none">→</span>
          <span className="opacity-90 overflow-hidden text-ellipsis whitespace-nowrap">{displayName(to)}</span>
          {undoButton}
        </>
      )}
    </div>
  );
}
