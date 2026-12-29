import { useSyncExternalStore } from 'react';
import { invoke } from './transport';
import { isReadOnly } from './readOnly';
import { noteRemovalBackup } from './removalBackup';

// A delete is refused when the folder of a model cannot be seen (share disconnected, drive not
// mounted, folder deleted outside the app): nothing is known about the file then. Every delete
// path (single, selection, folder; desktop and web) asks here whether the entries shall leave the
// catalog only. One dialog (`UnreachableRemovalDialog`) shows the question.
const REFUSALS = new Set(['storageOffline', 'catalogRootNotMounted', 'storage_offline']);
export const isUnreachableRefusal = (code: unknown): code is string => typeof code === 'string' && REFUSALS.has(code);

export interface UnreachableQuestion { folder: string | null; answer: (remove: boolean) => void }
let question: UnreachableQuestion | null = null;
let dialogs = 0;
const listeners = new Set<() => void>();
const set = (next: UnreachableQuestion | null) => { question = next; listeners.forEach(listener => listener()); };

// Stable, so React subscribes once per mounted dialog; the last dialog to go declines an open question.
function subscribe(listener: () => void) {
  listeners.add(listener); dialogs += 1;
  return () => { listeners.delete(listener); dialogs -= 1; if (dialogs === 0 && question) question.answer(false); };
}
/** For the dialog: the open question, and the sign that somebody can show it. */
export function useUnreachableQuestion(): UnreachableQuestion | null {
  return useSyncExternalStore(subscribe, () => question);
}

/**
 * Asks whether the given entries shall be removed from the catalog only and does it after a "yes".
 * Returns the removed IDs; empty when declined, when nothing can ask, or when every file is back.
 * Never deletes or moves a file: the desktop re-checks each entry and skips one whose file is
 * there again, the web removal is a database change.
 */
export async function offerUnreachableRemoval(fileIds: string[], folder: string | null = null): Promise<string[]> {
  const ids = [...new Set(fileIds)];
  if (!ids.length || dialogs === 0 || question) return [];
  const confirmed = await new Promise<boolean>(resolve => set({ folder, answer: (remove) => { set(null); resolve(remove); } }));
  if (!confirmed) return [];
  if (isReadOnly()) {
    noteRemovalBackup(await invoke('remove_files_from_catalog', { fileIds: ids }));
    return ids;
  }
  const answer = await invoke<{ fileIds: string[] }>('remove_unreachable_files', { fileIds: ids });
  noteRemovalBackup(answer);
  return answer?.fileIds ?? [];
}

/** A delete command behind the question: a refusal that was answered with "remove" counts as done. */
export async function deleteOrOfferRemoval<T>(fileIds: string[], run: () => Promise<T>): Promise<T | void> {
  try { return await run(); }
  catch (error) {
    const refusal = error as { message?: unknown; params?: unknown } | null;
    if (!isUnreachableRefusal(refusal?.message)) throw error;
    const folder = Array.isArray(refusal?.params) && typeof refusal.params[0] === 'string' ? refusal.params[0] : null;
    if (!(await offerUnreachableRemoval(fileIds, folder)).length) throw error;
  }
}
