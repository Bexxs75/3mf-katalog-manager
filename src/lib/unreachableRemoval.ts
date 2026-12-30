import { useSyncExternalStore } from 'react';
import { invoke } from './transport';
import { isReadOnly } from './readOnly';
import { noteRemovalBackup } from './removalBackup';
import { REMOVAL_PASSWORD_FROM } from './api/diskSync';
import { fileOpsMessage } from './fileOpsErrors';

// A delete is refused when the folder of a model cannot be seen (share disconnected, drive not
// mounted, folder deleted outside the app): nothing is known about the file then. Every delete
// path (single, selection, folder; desktop and web) asks here whether the entries shall leave the
// catalog only. One dialog (`UnreachableRemovalDialog`) shows the question.
const REFUSALS = new Set(['storageOffline', 'catalogRootNotMounted', 'storage_offline']);
export const isUnreachableRefusal = (code: unknown): code is string => typeof code === 'string' && REFUSALS.has(code);

export interface UnreachableQuestion {
  folder: string | null; count: number;
  /** Web: the server removes this many entries only with the password. */
  needsPassword: boolean;
  /** Why the question is asked again (the password was refused). */
  error: string | null;
  answer: (remove: boolean, password?: string) => void;
}
let question: UnreachableQuestion | null = null;
let dialogs = 0;
let running = false;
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
  // One removal at a time, from the question to the end of its request: while a password is being
  // checked no question is shown, and a second removal must not take the dialog in that gap.
  if (!ids.length || dialogs === 0 || running) return [];
  running = true;
  try { return await askAndRemove(ids, folder); } finally { running = false; }
}
async function askAndRemove(ids: string[], folder: string | null): Promise<string[]> {
  const web = isReadOnly();
  let needsPassword = web && ids.length >= REMOVAL_PASSWORD_FROM;
  let error: string | null = null;
  for (;;) {
    const reply = await new Promise<{ remove: boolean; password?: string }>(resolve => set({ folder, count: ids.length, needsPassword, error, answer: (remove, password) => { set(null); resolve({ remove, password }); } }));
    if (!reply.remove) return [];
    if (!web) {
      const answer = await invoke<{ fileIds: string[] }>('remove_unreachable_files', { fileIds: ids });
      noteRemovalBackup(answer);
      return answer?.fileIds ?? [];
    }
    try {
      noteRemovalBackup(await invoke('remove_files_from_catalog', needsPassword ? { fileIds: ids, password: reply.password } : { fileIds: ids }));
      return ids;
    } catch (reason) {
      // A refused password changed nothing: the same question again, with the field and the reason.
      const kind = (reason as { kind?: unknown } | null)?.kind;
      // Nobody left to ask again (the dialog went away meanwhile): the refusal goes to the caller.
      if ((kind !== 'password_invalid' && kind !== 'password_required') || dialogs === 0) throw reason;
      needsPassword = true; error = fileOpsMessage(kind);
    }
  }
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
