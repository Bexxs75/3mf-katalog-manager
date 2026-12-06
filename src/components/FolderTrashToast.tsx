import { useEffect } from 'react';
import { useT, useFormatCount } from '../i18n/LanguageContext';
import type { FolderTrashResult } from '../types';
import { UndoControl } from './MoveToast';

// Longer than the rename toast: partial results carry more to read.
const DURATION_MS = 8000;
// With "Undo": long enough to find the button, read the hint and decide (as in the move toast).
const UNDO_DURATION_MS = 15000;
const NAMES_SHOWN = 2;

const lastSegment = (path: string) => path.split(/[/\\]/).filter(Boolean).pop() ?? path;

/** "(a, b, …)" with at most two names, so a long list cannot blow up the toast. */
function nameList(paths: string[]) {
  // The web reports failures by ID only, so there may be no name to show.
  const shown = paths.filter(Boolean).slice(0, NAMES_SHOWN).map(lastSegment).join(', ');
  if (!shown) return '';
  return ` (${shown}${paths.length > NAMES_SHOWN ? ', …' : ''})`;
}

/**
 * Outcome of moving a folder to the app trash, including folders and files that could not follow; disappears by itself (`onDone`).
 * `onUndo` shows the "Undo" button; the undo itself is the caller's.
 */
export function FolderTrashToast({ result, onUndo, onDone }: { result: FolderTrashResult; onUndo?: () => void; onDone: () => void }) {
  const t = useT();
  const formatCount = useFormatCount();
  useEffect(() => {
    const timer = setTimeout(onDone, onUndo ? UNDO_DURATION_MS : DURATION_MS);
    return () => clearTimeout(timer);
  }, [result, onDone, !!onUndo]); // eslint-disable-line react-hooks/exhaustive-deps

  const parts = [formatCount(t('trashFolderDone'), result.trashedModelCount)];
  if (result.keptOnDisk.length > 0) parts.push(formatCount(t('trashFolderKept'), result.keptOnDisk.length) + nameList(result.keptOnDisk));
  if (result.failed.length > 0) parts.push(formatCount(t('trashFolderFailed'), result.failed.length) + nameList(result.failed.map((f) => f.path)));
  return (
    <div
      className="fixed bottom-4 left-1/2 -translate-x-1/2 z-50 max-w-[min(90vw,420px)] px-4 py-2.5 rounded-[6px] border border-[var(--line-strong)] bg-[var(--ink)] text-[var(--bg)] text-small font-medium shadow-[var(--shadow)] flex items-center gap-1.5"
      role="status"
    >
      <span className="min-w-0 break-words">{parts.join('. ')}.</span>
      {onUndo && <UndoControl onUndo={onUndo} />}
    </div>
  );
}
