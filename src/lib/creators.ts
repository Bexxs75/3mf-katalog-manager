import type { ModelFile } from '../types';

/** Same limit as the backend; the input field uses it as maxLength. */
export const MAX_CREATOR_LENGTH = 200;

/** One entry of the creator filter: `key` selects, `label` is the most frequent spelling. */
export interface CreatorFacet { key: string; label: string; count: number }

/**
 * The cleaned form of a creator text: control characters and line breaks become blanks, runs of
 * blanks collapse and the ends are trimmed. The backend does the same when it saves a value.
 */
export function cleanCreator(value: string | null | undefined): string {
  return (value ?? '').replace(/[\u0000-\u001f\u007f-\u009f]/g, ' ').replace(/\s+/g, ' ').trim();
}

/** Spellings that differ only in case or blanks belong to one creator. */
export function creatorKey(value: string | null | undefined): string | null {
  const cleaned = cleanCreator(value);
  return cleaned ? cleaned.toLowerCase() : null;
}

export function matchesCreator(model: Pick<ModelFile, 'creator'>, key: string | null): boolean {
  return !key || creatorKey(model.creator) === key;
}

/**
 * The creators of the given models with their counts, most used first. Counted over the same
 * list the folder counts use (the whole catalog), so the numbers do not jump with other filters.
 */
export function creatorFacets(models: ReadonlyArray<Pick<ModelFile, 'creator'>>): CreatorFacet[] {
  const groups = new Map<string, Map<string, number>>();
  for (const model of models) {
    const key = creatorKey(model.creator);
    if (!key) continue;
    const spellings = groups.get(key) ?? new Map<string, number>();
    const spelling = cleanCreator(model.creator);
    spellings.set(spelling, (spellings.get(spelling) ?? 0) + 1);
    groups.set(key, spellings);
  }
  return [...groups].map(([key, spellings]) => {
    const [label] = [...spellings].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))[0];
    return { key, label, count: [...spellings.values()].reduce((sum, n) => sum + n, 0) };
  }).sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));
}
