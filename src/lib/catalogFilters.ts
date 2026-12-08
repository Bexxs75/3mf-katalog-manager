import { licenseUsage, type LicenseUsage } from './licenses';
import { matchesCreator } from './creators';
import { isFileInFolderOrDescendant } from './folderTree';
import { tagMatches } from './autoTags';
import { applyToolView, type RecentSnapshot, type ToolView } from './toolViews';
import { modelMayFitBed, type Dimensions3 } from './buildPlateFit';
import { fileKindOf, type FileKindFilter } from './fileKind';
import type { Language } from '../i18n/types';
import type { ModelFile, Folder, SortKey, SortDirection } from '../types';

export interface CatalogFilterCriteria {
  printStatus?: ModelFile['printStatus'] | null;
  usage?: LicenseUsage | null;
  // Key of the chosen creator (see `creatorKey`); spellings that differ only in case count as one.
  creator?: string | null;
  // Models only, slicer output only, or both (default): keeps G-code from flooding the model list.
  fileKind?: FileKindFilter;
  // Build volume of the chosen printer; hides models that certainly do not fit.
  // Models without known size stay visible.
  fitBed?: Dimensions3 | null;
  activeFolderId: string;
  // Whether a chosen folder also shows its subfolders' models (default); off keeps only the models directly in it.
  includeSubfolders?: boolean;
  activeTag: string | null;
  query: string;
  sort: SortKey;
  sortDirection?: SortDirection;
  // For searching in translated names of automatic tags.
  language?: Language;
  // Tool view of the sidebar; determines selection AND order.
  toolView?: ToolView | null;
  // Files whose bundle name matches the search; they pass the search like a name match.
  bundleMatchIds?: ReadonlySet<string>;
  // Reference time for "Recently added" (tests pin it).
  now?: Date;
  // Frozen lastViewedAt state for the "recent" view (see
  // useCatalogFilters); only relevant when toolView === 'recent'.
  recentSnapshot?: RecentSnapshot;
}

/** The sort the catalog starts every session with (not stored); the settings baseline compares against the same values. */
export const INITIAL_SORT: { sort: SortKey; sortDirection: SortDirection } = { sort: 'name', sortDirection: 'asc' };

export function defaultSortDirection(sort: SortKey): SortDirection {
  return (sort === 'name' || sort === 'printStatus') ? 'asc' : 'desc';
}

const sortValues: Record<SortKey, (model: ModelFile) => string | number | null> = {
  printStatus: m => Number(m.printStatus === 'printed'),
  name: m => m.name,
  imported: m => m.importedAt,
  modified: m => m.fileModifiedAt,
  size: m => m.fileSizeBytes,
  vol: m => m.volumeCm3,
  viewed: m => m.lastViewedAt,
};

const sortComparators: Record<SortKey, (a: ModelFile, b: ModelFile) => number> = {
  printStatus: (a, b) => Number(a.printStatus === 'printed') - Number(b.printStatus === 'printed'),
  name: (a, b) => a.name.localeCompare(b.name),
  imported: (a, b) => a.importedAt.localeCompare(b.importedAt),
  modified: (a, b) => (a.fileModifiedAt ?? '').localeCompare(b.fileModifiedAt ?? ''),
  size: (a, b) => a.fileSizeBytes - b.fileSizeBytes,
  vol: (a, b) => (a.volumeCm3 ?? 0) - (b.volumeCm3 ?? 0),
  viewed: (a, b) => (a.lastViewedAt ?? '').localeCompare(b.lastViewedAt ?? ''),
};

export function filterAndSortModels(
  models: ModelFile[],
  folders: Folder[],
  criteria: CatalogFilterCriteria,
): ModelFile[] {
  const { activeFolderId, includeSubfolders = true, activeTag, query, sort, language = 'de', toolView = null, now, recentSnapshot } = criteria;
  const base = toolView ? applyToolView(models, toolView, now ?? new Date(), recentSnapshot) : models;
  const matched = base
    .filter(m => !criteria.printStatus || (m.printStatus === 'printed') === (criteria.printStatus === 'printed'))
    .filter(m => !criteria.usage || licenseUsage(m.license) === criteria.usage)
    .filter(m => matchesCreator(m, criteria.creator ?? null))
    .filter(m => !criteria.fileKind || criteria.fileKind === 'all' || fileKindOf(m) === criteria.fileKind)
    .filter(m => !criteria.fitBed || modelMayFitBed(m.dimensionsMm, criteria.fitBed, m.plateDimensions, m.plateCount))
    .filter((m) => activeFolderId === 'all' || (includeSubfolders ? isFileInFolderOrDescendant(m.folderId, activeFolderId, folders) : m.folderId === activeFolderId))
    .filter((m) => !activeTag || m.tags.includes(activeTag))
    .filter((m) => {
      if (!query) return true;
      const q = query.toLowerCase();
      return (
        m.name.toLowerCase().includes(q) ||
        m.path.toLowerCase().includes(q) ||
        (m.creator?.toLowerCase().includes(q) ?? false) ||
        m.tags.some((tag) => tagMatches(tag, q, language)) ||
        (criteria.bundleMatchIds?.has(m.id) ?? false)
      );
    });
  if (toolView) return matched;
  const sign = (criteria.sortDirection ?? defaultSortDirection(sort)) === 'asc' ? 1 : -1;
  return matched.sort((a, b) => {
    const x = sortValues[sort](a);
    const y = sortValues[sort](b);
    if (x == null && y == null) return a.name.localeCompare(b.name);
    if (x == null) return 1;
    if (y == null) return -1;
    return sortComparators[sort](a, b) * sign || a.name.localeCompare(b.name);
  });
}

export function selectQueuedModels(models: ModelFile[]): ModelFile[] {
  return models
    .filter((m) => m.queuePosition !== null)
    .sort((a, b) => (a.queuePosition ?? 0) - (b.queuePosition ?? 0));
}

export interface SelectAllScope {
  activeFolderId: string;
  activeTag: string | null;
  query: string;
  collectionActive: boolean;
  toolViewActive: boolean;
}

/**
 * Ids that "select all" (Ctrl/Cmd+A and the toolbar button) marks. In a plain folder
 * view the list also shows the models of all subfolders; marking those too once
 * emptied a user's catalog by accident, so only the models directly in the folder
 * count there. In "All", a collection, a tag, a search or a tool view, everything
 * shown is marked.
 */
export function selectAllIds(displayed: ReadonlyArray<ModelFile>, scope: SelectAllScope): string[] {
  const plainFolder = scope.activeFolderId !== 'all' && scope.activeTag === null && scope.query.trim() === ''
    && !scope.collectionActive && !scope.toolViewActive;
  return displayed.filter((m) => !plainFolder || m.folderId === scope.activeFolderId).map((m) => m.id);
}

/** How much of a folder section is marked: none, a part, or every model of it. */
export function sectionSelectionState(ids: ReadonlyArray<string>, selected: ReadonlySet<string>): 'none' | 'some' | 'all' {
  const count = ids.filter((id) => selected.has(id)).length;
  return count === 0 ? 'none' : count === ids.length ? 'all' : 'some';
}

/**
 * The models whose mark has to flip for the section header box: all unmarked ones when the
 * section is not fully marked, otherwise every one of them (a second click clears it).
 * Models outside `ids` (other sections, subfolders) are never touched.
 */
export function sectionToggleIds(ids: ReadonlyArray<string>, selected: ReadonlySet<string>): string[] {
  const allMarked = ids.length > 0 && ids.every((id) => selected.has(id));
  return ids.filter((id) => selected.has(id) === allMarked);
}
