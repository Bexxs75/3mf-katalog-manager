import { useSyncExternalStore } from 'react';

// Before a large "remove from catalog" the desktop backs the catalog up and names the archive in
// its answer. The removal starts in several places (models, selection, folder menu); they all
// report here, and one notice shows where the backup is.
let current: string | null = null;
const listeners = new Set<() => void>();
function set(path: string | null) {
  if (current === path) return;
  current = path;
  listeners.forEach(listener => listener());
}

/** Takes the answer of a removal command; anything without a backup path (web, small removals) is ignored. */
export function noteRemovalBackup(answer: unknown) {
  const path = answer && typeof answer === 'object' ? (answer as { backupPath?: unknown }).backupPath : undefined;
  if (typeof path === 'string' && path !== '') set(path);
}
export function dismissRemovalBackup() {
  set(null);
}
export function useRemovalBackup(): string | null {
  return useSyncExternalStore(
    (listener) => { listeners.add(listener); return () => { listeners.delete(listener); }; },
    () => current,
  );
}
