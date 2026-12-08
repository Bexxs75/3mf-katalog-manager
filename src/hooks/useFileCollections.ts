import { useEffect, useState } from 'react';
import { listFileCollections } from '../lib/api/collections';
import type { Collection } from '../types';

/**
 * The collections a file is in. Reloaded when the list of collections changes (an add, a
 * remove or a rename refreshes it), so the chips follow without a second source of truth.
 */
export function useFileCollections(fileId: string | undefined, collections: Collection[]): Collection[] {
  const [members, setMembers] = useState<Collection[]>([]);
  useEffect(() => {
    if (!fileId) { setMembers([]); return; }
    let stale = false;
    listFileCollections(fileId).then(
      (list) => { if (!stale) setMembers(list); },
      () => { if (!stale) setMembers([]); },
    );
    return () => { stale = true; };
  }, [fileId, collections]);
  return members;
}
