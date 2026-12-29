import type { CapInfo, ConnectorSourcePart, FitResult, SplitOpArgs, SplitOutput } from './api/splitter';
import type { Vec3 } from './splitPlanes';

/** The three kinds the panel offers: a peg fixed to one part, a loose dowel, a ridge with groove. */
export type ConnectorKind = 'pin' | 'dowel' | 'rim';
export type ConnectorFit = 'loose' | 'normal' | 'tight';

/** Gap on each side, in mm. The values are a starting point; printers differ. */
export const FIT_CLEARANCE_MM: Record<ConnectorFit, number> = { loose: 0.3, normal: 0.2, tight: 0.1 };

/** One cut face shared by two parts. `partA` gets the pegs (or the ridge). */
export interface FacePair { capA: string; capB: string; partA: number; partB: number; areaMm2: number; normal: Vec3 }

/** The parts of a result as the connector tools see them (file, part id, cut faces). */
export function sourcePartsOf(source: SplitOutput | null): ConnectorSourcePart[] {
  if (!source) return [];
  if ('files' in source) return source.connectorParts.length ? source.connectorParts : source.files.map(file => ({ file, partId: null, caps: [] } as ConnectorSourcePart));
  return source.parts.map((p): ConnectorSourcePart => ({ file: p.file ?? '', partId: p.partId ?? null, objectId: p.objectId, caps: p.caps ?? [] }));
}

/** Whether connectors can go onto a result at all: two of its parts share a cut face. */
export const hasConnectorFaces = (source: SplitOutput | null): boolean => facePairs(sourcePartsOf(source)).length > 0;

/**
 * Every face two parts share, listed once. Side A is the part that comes first, so a part
 * between two others gets pegs on one face and sockets on the other.
 */
export function facePairs(parts: ConnectorSourcePart[]): FacePair[] {
  const pairs: FacePair[] = [];
  parts.forEach((part, a) => {
    if (!part.partId) return;
    for (const cap of part.caps) {
      const b = parts.findIndex(other => other.partId === cap.pair?.partId);
      if (b <= a) continue;
      const other = parts[b].caps.find(c => c.capId === cap.pair?.capId);
      if (!other || other.pair?.capId !== cap.capId || other.pair.partId !== part.partId) continue;
      pairs.push({ capA: cap.capId, capB: other.capId, partA: a, partB: b, areaMm2: Math.min(cap.areaMm2, other.areaMm2), normal: cap.normal });
    }
  });
  return pairs;
}

export interface AutoSize { sizeMm: number; lengthMm: number; rimWidthMm: number; rimHeightMm: number; rimEdgeMm: number }

const half = (v: number) => Math.round(v * 2) / 2;
/** Largest angle the engine accepts for a tilted connector. */
export const MAX_TILT_DEG = 45;
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/**
 * Connector size from the smallest selected face: about a fifth of its width (√area), between
 * 3 and 10 mm, and a depth a little more than the size. `thicknessMm` (the thinnest part
 * measured along the face normal) keeps the socket inside the part with some wall behind it.
 * One size serves every face of the run, so the smallest face decides.
 */
export function autoSize(minAreaMm2: number, thicknessMm = Infinity): AutoSize {
  const width = Math.sqrt(Math.max(0, minAreaMm2));
  const sizeMm = clamp(half(width * 0.2), 3, 10);
  const lengthMm = clamp(Math.min(half(sizeMm * 1.2), half(thicknessMm / 2 - 1)), 1.5, 12);
  const rimWidthMm = clamp(half(width * 0.06), 1.5, 3);
  const rimHeightMm = clamp(Math.min(half(rimWidthMm * 1.25), half(thicknessMm / 2 - 1)), 1, 4);
  return { sizeMm, lengthMm, rimWidthMm, rimHeightMm, rimEdgeMm: rimWidthMm };
}

/** Extent of an axis-aligned box along `normal`: an upper bound for the part's thickness there. */
export function extentAlong(size: Vec3, normal: Vec3): number {
  return size.reduce((sum, value, k) => sum + Math.abs(value * normal[k]), 0);
}

/** What the user set: the kind, the fit and anything changed under "Advanced" (absent = automatic). */
export interface ConnectorChoice {
  kind: ConnectorKind;
  fit: ConnectorFit;
  shape: 'cylinder' | 'triangular_prism' | 'cuboid';
  /** Pegs or dowels with a rim around them. */
  withRim: boolean;
  custom: Partial<AutoSize & { clearanceMm: number; axialClearanceMm: number }>;
  count: { kind: 'area'; cm2: number } | { kind: 'fixed'; count: number };
  minWallMm: number;
  minSpacingMm: number;
  /** Pegs and dowels only: along the face normal, or tilted to follow a slanted part. */
  axis: 'normal' | 'tilted';
  /** For `tilted`: a fixed angle in degrees, or null to let the engine choose. */
  tiltDeg: number | null;
}

export type ConnectorSettings = Omit<SplitOpArgs['add_connectors'], 'parts' | 'pairs'>;

/** The engine settings for a choice; automatic values fill in what the user left alone. */
export function connectorSettings(choice: ConnectorChoice, auto: AutoSize): ConnectorSettings {
  const value = { ...auto, ...choice.custom };
  const clearanceMm = choice.custom.clearanceMm ?? FIT_CLEARANCE_MM[choice.fit];
  const axialClearanceMm = choice.custom.axialClearanceMm ?? clearanceMm;
  const rim = choice.kind === 'rim' || choice.withRim;
  return {
    spec: { shape: choice.kind === 'rim' ? 'none' : choice.shape, peg: choice.kind === 'dowel' ? 'body' : 'partial', sizeMm: value.sizeMm, lengthMm: value.lengthMm, clearanceMm, axialClearanceMm },
    count: choice.count, minWallMm: choice.minWallMm, minSpacingMm: choice.minSpacingMm,
    ...(choice.kind !== 'rim' && choice.axis === 'tilted' && { axis: 'tilted' as const, ...(choice.tiltDeg !== null && { tiltDeg: clamp(choice.tiltDeg, 0, MAX_TILT_DEG) }) }),
    ...(rim && { rim: { widthMm: value.rimWidthMm, heightMm: value.rimHeightMm, edgeDistanceMm: value.rimEdgeMm, clearanceMm, axialClearanceMm } }),
  };
}

/** The engine's answer to `plan_connectors`. */
export interface ConnectorPlan { pairs: { capA: string; capB: string; points: Vec3[]; normal: Vec3; axis?: Vec3; tiltDeg?: number }[] }

/** A connector as the preview draws it: a disc of its real size on the cut face, plus its axis when tilted. */
export interface ConnectorMarker { point: Vec3; normal: Vec3; radiusMm: number; axis?: Vec3; lengthMm?: number }

/** `lengthMm`: depth per side; with a tilted axis the preview draws the peg's line that long. */
export function markersOf(plan: ConnectorPlan, sizeMm: number, lengthMm?: number): ConnectorMarker[] {
  return plan.pairs.flatMap(pair => pair.points.map(point => ({
    point, normal: pair.normal, radiusMm: sizeMm / 2,
    ...(pair.axis && { axis: pair.axis, ...(lengthMm !== undefined && { lengthMm }) }),
  })));
}

/** The largest tilt of a plan in degrees (0 when every connector is straight or the engine sends no angle). */
export const maxTiltDeg = (plan: ConnectorPlan): number => Math.max(0, ...plan.pairs.map(pair => pair.tiltDeg ?? 0));

/** The caps as the engine wants them (the fit planner adds a display label the engine rejects). */
export const plainCaps = (caps: CapInfo[]): CapInfo[] => caps.map(cap => { const { label: _label, ...plain } = cap as CapInfo & { label?: string }; return plain; });

/** The default choice of the connector step for a kind and a fit, with everything else automatic. */
export const simpleChoice = (kind: ConnectorKind, fit: ConnectorFit): ConnectorChoice => ({
  kind, fit, shape: 'cylinder', withRim: false, custom: {}, count: { kind: 'area', cm2: 4 }, minWallMm: 1.2, minSpacingMm: 2, axis: 'normal', tiltDeg: null,
});

/** The parts of a fit result as the connector step takes them: model-space caps and where each lies on the bed. */
export const fitConnectorParts = (result: FitResult): ConnectorSourcePart[] =>
  result.files.map(file => ({ file: file.file, partId: file.partId, objectId: file.objectId, caps: plainCaps(file.caps), placement: file.placement }));

/** The `parts` of a connector request for files of the session `sessionId`. */
export const requestParts = (sessionId: string, parts: ConnectorSourcePart[]): SplitOpArgs['add_connectors']['parts'] =>
  parts.filter(part => part.file && part.partId).map(part => ({
    input: `session:${sessionId}/${part.file}`, partId: part.partId!, objectId: part.objectId, caps: plainCaps(part.caps),
    ...(part.placement && { placement: part.placement }),
  }));

const REASONS: Record<string, string> = {
  rim_face_too_small: 'splitterErrRimFaceTooSmall', rim_depth_collision: 'splitterErrRimDepth',
  connector_face_too_small: 'splitterErrConnectorFaceTooSmall', connector_collision: 'splitterErrConnectorCollision',
  connector_placement_blocked: 'splitterErrConnectorPlacement',
};
/** The text key for the reason the engine gives when connectors do not work (as the app maps its errors). */
export const connectorReasonKey = (detail: string | undefined): string => REASONS[detail ?? ''] ?? 'splitterErrGeometryFailed';
