import { displayName } from './displayName';
import type { Folder, ModelFile } from '../types';

/** The rules of the model chooser (folder column, list, order), free of React so they can be tested on their own. */

/** Column ids that are no folder: everything, and the models that lie in no folder of the catalog. */
export const ALL_MODELS = 'all';
export const NO_FOLDER = 'none';

export const CHOOSER_SORTS = ['name', 'modified', 'imported', 'size', 'vol'] as const;
export type ChooserSort = typeof CHOOSER_SORTS[number];

export const TREE_WIDTH = { min: 170, max: 420, standard: 232 } as const;
export const LIST_WIDTH = { min: 220, max: 480, standard: 304 } as const;

/** What the chooser remembers without asking. `model_picker.rs` checks the same fields. */
export interface ChooserPrefs {
  folder: string;
  sort: ChooserSort;
  ascending: boolean;
  subfolders: boolean;
  treeWidth: number;
  listWidth: number;
  view: '3d' | 'image';
  /** Open folders; null until the user opened or closed one (then the top level is open). */
  expanded: string[] | null;
}

export const DEFAULT_CHOOSER_PREFS: ChooserPrefs = {
  folder: ALL_MODELS, sort: 'name', ascending: true, subfolders: true,
  treeWidth: TREE_WIDTH.standard, listWidth: LIST_WIDTH.standard, view: '3d', expanded: null,
};

const clamp = (value: number, { min, max }: { min: number; max: number }) => Math.round(Math.min(max, Math.max(min, value)));
export const clampTreeWidth = (value: number) => clamp(value, TREE_WIDTH);
export const clampListWidth = (value: number) => clamp(value, LIST_WIDTH);

/** Takes each remembered field that is usable; a damaged one falls back to its default alone. */
export function parseChooserPrefs(raw: unknown): ChooserPrefs {
  const value = (typeof raw === 'object' && raw !== null ? raw : {}) as Record<string, unknown>;
  const base = DEFAULT_CHOOSER_PREFS;
  const bool = (entry: unknown, fallback: boolean) => typeof entry === 'boolean' ? entry : fallback;
  const width = (entry: unknown, fallback: number, set: (n: number) => number) => typeof entry === 'number' && Number.isFinite(entry) ? set(entry) : fallback;
  return {
    folder: typeof value.folder === 'string' && value.folder ? value.folder : base.folder,
    sort: CHOOSER_SORTS.find(sort => sort === value.sort) ?? base.sort,
    ascending: bool(value.ascending, base.ascending),
    subfolders: bool(value.subfolders, base.subfolders),
    treeWidth: width(value.treeWidth, base.treeWidth, clampTreeWidth),
    listWidth: width(value.listWidth, base.listWidth, clampListWidth),
    view: value.view === 'image' ? 'image' : base.view,
    expanded: Array.isArray(value.expanded) ? value.expanded.filter((id): id is string => typeof id === 'string') : base.expanded,
  };
}

/** The folder and everything above it, nearest first. A damaged chain that runs in a circle ends. */
function chain(folderId: string, byId: ReadonlyMap<string, Folder>): Folder[] {
  const found: Folder[] = [];
  const seen = new Set<string>();
  for (let at = byId.get(folderId); at && !seen.has(at.id); at = at.parentId ? byId.get(at.parentId) : undefined) {
    seen.add(at.id);
    found.push(at);
  }
  return found;
}

const index = (folders: Folder[]) => new Map(folders.map(folder => [folder.id, folder]));

/** Models per folder with everything below it. `Folder.count` does not fit: it counts every kind of file. */
export function countByFolder(models: ModelFile[], folders: Folder[]): Map<string, number> {
  const byId = index(folders);
  const counts = new Map<string, number>([[ALL_MODELS, models.length], [NO_FOLDER, 0]]);
  const add = (id: string) => counts.set(id, (counts.get(id) ?? 0) + 1);
  const chains = new Map<string, string[]>();
  for (const model of models) {
    let ids = chains.get(model.folderId);
    if (!ids) { ids = chain(model.folderId, byId).map(folder => folder.id); chains.set(model.folderId, ids); }
    if (ids.length) ids.forEach(add); else add(NO_FOLDER);
  }
  return counts;
}

export interface TreeRow { folder: Folder; depth: number; expandable: boolean; open: boolean; parentId: string | null }

/** The visible rows of the folder column, top to bottom. */
export function treeRows(folders: Folder[], expanded: ReadonlySet<string>): TreeRow[] {
  const byId = index(folders);
  const children = new Map<string | null, Folder[]>();
  for (const folder of folders) {
    const parent = folder.parentId && byId.has(folder.parentId) ? folder.parentId : null;
    children.set(parent, [...(children.get(parent) ?? []), folder]);
  }
  const rows: TreeRow[] = [];
  const walk = (parent: string | null, depth: number) => {
    for (const folder of children.get(parent) ?? []) {
      const expandable = children.has(folder.id);
      const open = expandable && expanded.has(folder.id);
      rows.push({ folder, depth, expandable, open, parentId: parent });
      if (open) walk(folder.id, depth + 1);
    }
  };
  walk(null, 0);
  return rows;
}

/** The folders open at the start: the remembered ones (else the top level) and always the way to `target`. */
export function defaultExpanded(folders: Folder[], remembered: string[] | null, target: string): Set<string> {
  const byId = index(folders);
  const open = new Set(remembered ?? folders.filter(folder => !folder.parentId || !byId.has(folder.parentId)).map(folder => folder.id));
  chain(target, byId).slice(1).forEach(folder => open.add(folder.id));
  return open;
}

/** "Catalog / Household / Bath"; null for a model without a folder. */
export function folderPath(folderId: string, folders: Folder[] | ReadonlyMap<string, Folder>): string | null {
  const way = chain(folderId, Array.isArray(folders) ? index(folders) : folders as ReadonlyMap<string, Folder>);
  return way.length ? way.reverse().map(folder => displayName(folder.name)).join(' / ') : null;
}

export const matchesQuery = (name: string, query: string) => displayName(name).toLowerCase().includes(query.trim().toLowerCase());

/** A search looks through the whole catalog: a remembered folder would otherwise hide hits without a word. */
export function filterModels(models: ModelFile[], folders: Folder[], { folder, subfolders, query }: { folder: string; subfolders: boolean; query: string }): ModelFile[] {
  if (query.trim()) return models.filter(model => matchesQuery(model.name, query));
  if (folder === ALL_MODELS) return models;
  const byId = index(folders);
  if (folder === NO_FOLDER) return models.filter(model => !byId.has(model.folderId));
  if (!subfolders) return models.filter(model => model.folderId === folder);
  const inside = new Set(folders.filter(entry => chain(entry.id, byId).some(above => above.id === folder)).map(entry => entry.id));
  return models.filter(model => inside.has(model.folderId));
}

// The splitter names a set of parts "<model>-geteilt" in the language of the app at that time, adds "-2" when the
// name was taken, and then a number ("_Teil01", the same in every language) or a colour label.
const SPLIT_PART = /-(?:geteilt|split|dividido|découpé)(?:-\d+)?(?:_Teil\d{2,}| – (?:Farbe|Colou?r|Couleur) \d+.*)$/iu;
const withoutEnding = (name: string) => displayName(name).replace(/\.[^./\\]*$/, '');

/** A file the splitter saved as one part of a model, told by its name alone (a renamed part is not recognised). */
export const isSplitPart = (name: string) => SPLIT_PART.test(withoutEnding(name).normalize('NFC'));

const time = (value: string | null) => { const ms = value ? Date.parse(value) : NaN; return Number.isNaN(ms) ? null : ms; };
const SORT_VALUE: Record<Exclude<ChooserSort, 'name'>, (model: ModelFile) => number | null> = {
  modified: model => time(model.fileModifiedAt),
  imported: model => time(model.importedAt),
  size: model => model.fileSizeBytes,
  vol: model => model.volumeCm3,
};

export function sortModels(models: ModelFile[], sort: ChooserSort, ascending: boolean, partsLast: boolean, language?: string): ModelFile[] {
  const collator = new Intl.Collator(language, { numeric: true });
  // Without the ending first: "-" sorts before ".", so "x.3mf" would follow its parts "x-geteilt_Teil01.3mf".
  const rows = models.map(model => ({ model, stem: withoutEnding(model.name), part: partsLast && isSplitPart(model.name), value: sort === 'name' ? null : SORT_VALUE[sort](model) }));
  const direction = ascending ? 1 : -1;
  const byName = (a: typeof rows[number], b: typeof rows[number]) => collator.compare(a.stem, b.stem) || collator.compare(a.model.name, b.model.name);
  rows.sort((a, b) => {
    if (a.part !== b.part) return a.part ? 1 : -1;
    if (sort === 'name') return direction * byName(a, b);
    if (a.value === null || b.value === null) return a.value === b.value ? byName(a, b) : a.value === null ? 1 : -1;
    return direction * (a.value - b.value) || byName(a, b);
  });
  return rows.map(row => row.model);
}

/** The folder to open on: the remembered one, unless it is gone or would not show the model the splitter has open. */
export function startFolder(prefs: ChooserPrefs, folders: Folder[], current: ModelFile | undefined): string {
  const known = prefs.folder === ALL_MODELS || prefs.folder === NO_FOLDER || folders.some(folder => folder.id === prefs.folder);
  const remembered = known ? prefs.folder : ALL_MODELS;
  if (!current || filterModels([current], folders, { folder: remembered, subfolders: prefs.subfolders, query: '' }).length) return remembered;
  return folders.some(folder => folder.id === current.folderId) ? current.folderId : NO_FOLDER;
}

/** Cuts the middle out, because part number and variant stand at the end of a name. */
export function shortenMiddle(name: string, max: number): string {
  const letters = Array.from(name);
  if (letters.length <= max) return name;
  const tail = Math.floor(max * 0.62);
  return `${letters.slice(0, Math.max(1, max - tail - 1)).join('')}…${letters.slice(-tail).join('')}`;
}
