import type { ParsedMesh } from './parseModelGeometry';
import type { SplitFigure } from './api/splitter';
import { boundsOf, type Box } from './splitPlanes';

/** Engine commands that together allow working on single figures of a file (older engines lack them). */
export const FIGURE_COMMANDS = ['list_objects', 'select_objects'] as const;

/** One figure of the model as the splitter lists it. */
export interface FigureRow {
  objectId: number;
  /** The figure's name; several figures of the same name get their number in the file. */
  label: string;
  plate: number | null;
  /**
   * Triangles of the figure in the file; from an engine that does not count them, the ones the
   * view draws (simplified for large models; 0 when the view has none of its meshes).
   */
  triangles: number;
  /** Whether `triangles` are the file's own (false: the view's, maybe simplified). */
  exact: boolean;
}

/**
 * The figures the user can choose from: the engine's list, in its order, with what the view knows
 * of them. Empty when there is nothing to choose (fewer than two figures, or a view without
 * figure ids, so the list could not be matched to the 3D view).
 */
export function figureRows(figures: SplitFigure[], meshes: ParsedMesh[], unnamed: (n: number) => string): FigureRow[] {
  if (figures.length < 2 || !meshes.some(m => m.objectId !== undefined)) return [];
  const triangles = new Map<number, number>();
  for (const mesh of meshes) if (mesh.objectId !== undefined) triangles.set(mesh.objectId, (triangles.get(mesh.objectId) ?? 0) + mesh.index.length / 3);
  const names = figures.map((f, i) => f.name?.trim() || unnamed(i + 1));
  const count = new Map<string, number>();
  for (const name of names) count.set(name, (count.get(name) ?? 0) + 1);
  const seen = new Map<string, number>();
  return figures.map((f, i) => {
    const name = names[i];
    const n = (seen.get(name) ?? 0) + 1;
    seen.set(name, n);
    const exact = typeof f.triangles === 'number';
    return { objectId: f.objectId, label: count.get(name)! > 1 ? `${name} (${n})` : name, plate: f.plate ?? null,
      triangles: exact ? f.triangles! : triangles.get(f.objectId) ?? 0, exact };
  });
}

/** Figure of every mesh, in mesh order (null for a mesh that belongs to none). */
export const figureOfMesh = (meshes: ParsedMesh[]): (number | null)[] => meshes.map(m => m.objectId ?? null);

/** The box of the chosen figures, or of the whole model when the choice draws nothing. */
export function chosenBox(meshes: ParsedMesh[], chosen: ReadonlySet<number> | null, whole: Box): Box {
  if (!chosen) return whole;
  return boundsOf(meshes.filter(m => m.objectId === undefined || chosen.has(m.objectId)).map(m => m.position)) ?? whole;
}

/** What the engine gets: the chosen ids, or nothing when every figure is chosen (the whole file). */
export function scopeIds(rows: FigureRow[], chosen: ReadonlySet<number> | null): number[] | undefined {
  if (!chosen || !rows.length || rows.every(r => chosen.has(r.objectId))) return undefined;
  return rows.filter(r => chosen.has(r.objectId)).map(r => r.objectId);
}

/**
 * The choice after a click on a figure: alone, or with `add` (Ctrl/Shift) added to or taken out
 * of the choice. The last chosen figure cannot be taken out; `null` means all figures.
 */
export function pickFigure(rows: FigureRow[], chosen: ReadonlySet<number> | null, id: number, add: boolean): Set<number> | null {
  const all = rows.map(r => r.objectId);
  const current = new Set(chosen ?? all);
  let next: Set<number>;
  if (!add) next = new Set([id]);
  else {
    next = new Set(current);
    if (next.has(id)) { if (next.size > 1) next.delete(id); } else next.add(id);
  }
  return all.every(x => next.has(x)) ? null : next;
}

/** Ticking a figure in the list: in or out, never the last one out. */
export function toggleFigure(rows: FigureRow[], chosen: ReadonlySet<number> | null, id: number): Set<number> | null {
  return pickFigure(rows, chosen, id, true);
}
