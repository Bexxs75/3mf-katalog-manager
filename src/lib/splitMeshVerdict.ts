import type { CheckMeshResult } from './api/splitter';

export type MeshVerdictLevel = 'green' | 'yellow' | 'red';
export interface MeshVerdict {
  level: MeshVerdictLevel;
  unclean: boolean;
  holes: number;
  openEdges: number;
  looseParts: number;
  intersections: number;
}

/**
 * One traffic light for the whole model: red when it is not closed (holes, open edges), yellow when only
 * loose parts or self-intersections turned up, green otherwise. Null when there was nothing to check.
 */
export function meshVerdict(result: CheckMeshResult): MeshVerdict | null {
  if (!result.objects.length) return null;
  const sum = (pick: (r: CheckMeshResult['objects'][number]['report']) => number) => result.objects.reduce((n, o) => n + pick(o.report), 0);
  const holes = sum(r => r.holes.length);
  const openEdges = sum(r => r.open_edges.count);
  const looseParts = sum(r => Math.max(0, (r.partCount ?? r.parts.length) - 1));
  const intersections = sum(r => r.self_intersections?.count ?? 0);
  const open = holes > 0 || openEdges > 0 || result.objects.some(o => !o.report.watertight);
  return { unclean: open && !holes && !openEdges, level: open ? 'red' : looseParts > 0 || intersections > 0 ? 'yellow' : 'green', holes, openEdges, looseParts, intersections };
}
