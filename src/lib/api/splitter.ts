import { Channel } from '@tauri-apps/api/core';
import { invoke } from '../transport';
import type { CutPlane } from '../splitPlanes';
import type { ImportResultDto } from '../../types';

/** `prepare` (the catalog writes the engine's input), then the engine's `read`, `cut`, `write`. */
export type SplitStage = 'prepare' | 'read' | 'cut' | 'write';

export interface SplitProgress {
  stage: SplitStage | string;
  done: number;
  total: number | null;
}

export interface SplitPart {
  file?: string;
  partId?: string | null;
  objectId?: number | null;
  caps?: CapInfo[];
  index: number;
  triangles: number;
  volumeMm3: number;
  bboxMin: [number, number, number];
  bboxMax: [number, number, number];
  /** Side of every plane, in request order: 1 = side A (in front of the plane), -1 = side B. */
  sides: number[];
  watertight: boolean;
}

export interface SplitResult {
  sessionId: string;
  parts: SplitPart[];
  backend: string;
  /** False for an approximating geometry module: the result is a preview only. */
  exact: boolean;
  capped: boolean;
}

export type PartFormat = '3mf' | 'stl';

export interface SavedParts {
  folder: string;
  fileNames: string[];
  fileIds: string[];
  bundleId: string | null;
  imported: ImportResultDto | null;
}

const isWeb = () => import.meta.env.VITE_TARGET === 'web';
const unavailable = () => Promise.reject({ message: 'addonUnavailable', expected: true });

export function cutPlane(fileId: string, planes: CutPlane[], cap: boolean, onProgress: (p: SplitProgress) => void): Promise<SplitResult> {
  // Inline comparison: the build removes the Channel use from the web bundle only when it can fold the condition.
  if (import.meta.env.VITE_TARGET === 'web') return unavailable();
  const channel = new Channel<SplitProgress>();
  channel.onmessage = onProgress;
  return invoke<SplitResult>('splitter_cut_plane', { fileId, planes, cap, onProgress: channel });
}

export const cancelSplit = (): Promise<void> => (isWeb() ? Promise.resolve() : invoke<void>('splitter_cancel'));

export const discardSplit = (sessionId: string): Promise<void> =>
  isWeb() ? Promise.resolve() : invoke<void>('splitter_discard', { sessionId });

export const saveSplitToCatalog = (sessionId: string, indices: number[], format: PartFormat, linkOriginal: boolean, name?: string): Promise<SavedParts> =>
  isWeb() ? unavailable() : invoke<SavedParts>('splitter_save_to_catalog', { sessionId, indices, format, linkOriginal, name: name || null });

export const exportSplitParts = (sessionId: string, indices: number[], format: PartFormat, name?: string): Promise<SavedParts | null> =>
  isWeb() ? unavailable() : invoke<SavedParts | null>('splitter_export_parts', { sessionId, indices, format, name: name || null });

export interface CapInfo {
  capId: string;
  plane: number;
  areaMm2: number;
  centroid: [number, number, number];
  normal: [number, number, number];
  pair: { partId: string; capId: string } | null;
}

export interface ConnectorSourcePart {
  file: string;
  partId: string | null;
  objectId?: number | null;
  caps: CapInfo[];
}

export interface AnalyzeColorsResult {
  objects: {
    objectId: number;
    islandCount: number;
    filaments?: { filament: number; islands: number; areaMm2: number }[];
    islands: { islandId: number; filament: number; triangles: number; areaMm2: number; zRangeMm: [number, number] }[];
    rating: string;
    reasons: string[];
    warnings: string[];
    savings: null | {
      before: { changes: number; timeSeconds: number; filamentGrams: number };
      after: { changes: number; timeSeconds: number; filamentGrams: number };
      plates: number; savedTimeSeconds: number; savedFilamentGrams: number;
    };
  }[];
}
export interface FitResult {
  runId: string;
  alreadyFits: boolean;
  parts: number;
  plans: { objectId: number; plan: {
    partCount: number; allFit: boolean;
    parts: { index: number; fits: boolean }[];
    faces: { number: number; areaMm2: number; labels: { label: string; part: number }[] }[];
  } }[];
  files: (ConnectorSourcePart & { placement: number[]; caps: (CapInfo & { label: string })[] })[];
}
export interface CheckMeshResult {
  objects: { objectId: number; report: {
    holes: unknown[]; open_edges: { count: number }; parts: unknown[]; partCount?: number;
    self_intersections: { count: number } | null; watertight: boolean;
  } }[];
}
export interface SplitOpArgs {
  analyze_colors: Record<string, never>;
  /** `input`: a file of a result (`session:<id>/<file>`); without it the opened model. */
  check_mesh: { objectId?: number; input?: string };
  color_split: { selection: { kind: 'all' } | { kind: 'color'; filament: number }; method: 'patch'; inlayDepthMm: number; mergeInverted: boolean };
  smooth_paint: { strength: number; maxMoveMm?: number; method?: 'laplace' | 'taubin' };
  plan_fit: { printerId: string; marginMm?: number; options: { orientation: 'free' | 'fixed' } };
  fit_to_printer: SplitOpArgs['plan_fit'];
  repair_mesh: { holeFill: 'all' | 'none'; minPartVolume: number | null; input?: string };
  simplify_mesh: { keepPercent: number };
  add_connectors: {
    /** Every part of the result; a pair takes side A from the part holding `capA`. */
    parts: { input: string; partId: string; objectId?: number | null; caps: CapInfo[] }[];
    pairs: { capA: string; capB: string }[];
    spec: { shape: 'none' | 'triangular_prism' | 'cylinder' | 'cuboid'; peg: 'partial' | 'body'; sizeMm: number; lengthMm: number; clearanceMm: number; axialClearanceMm?: number };
    count: { kind: 'area'; cm2: number } | { kind: 'fixed'; count: number };
    minWallMm: number; minSpacingMm: number;
    rim?: { widthMm: number; heightMm: number; edgeDistanceMm: number; clearanceMm: number; axialClearanceMm: number };
  };
  /** Same checks as add_connectors; answers with the positions and writes nothing. */
  plan_connectors: SplitOpArgs['add_connectors'];
}
export interface SplitOpResults {
  analyze_colors: AnalyzeColorsResult;
  check_mesh: CheckMeshResult;
  color_split: { runId: string; parts: { file: string; partId: string; objectId: number }[]; cuts: { cutId: string; partA: string; partsB: string[] }[]; warnings: string[] };
  smooth_paint: { runId: string; file: string; objects: { objectId: number }[] };
  plan_fit: FitResult;
  fit_to_printer: FitResult;
  repair_mesh: { files: string[]; objects: { objectId: number }[] };
  simplify_mesh: SplitOpResults['repair_mesh'];
  add_connectors: { parts: { file: string; objectId: number | null; dowel: boolean; watertight: boolean; volumeMm3: number }[] };
  plan_connectors: { pairs: { capA: string; capB: string; points: [number, number, number][]; normal: [number, number, number] }[] };
}
export type SplitOp = keyof SplitOpArgs;
export interface SplitFileInfo { file: string; triangles: number; sizeMm: [number, number, number] }
export interface SplitOpResponse<T> { sessionId: string | null; result: T; files: string[]; fileInfo?: SplitFileInfo[] }

export function runSplitOp<O extends SplitOp>(fileId: string, op: O, args: SplitOpArgs[O], onProgress: (p: SplitProgress) => void): Promise<SplitOpResponse<SplitOpResults[O]>> {
  // Inline comparison: the build removes the Channel use from the web bundle only when it can fold the condition.
  if (import.meta.env.VITE_TARGET === 'web') return unavailable();
  const channel = new Channel<SplitProgress>();
  channel.onmessage = onProgress;
  return invoke('splitter_run', { fileId, op, args, onProgress: channel });
}

/** Save/export indices always refer to files, never to the engine's object records. */
export interface FileSplitResult {
  sessionId: string;
  files: string[];
  connectorParts: ConnectorSourcePart[];
  fileInfo?: SplitFileInfo[];
  withConnectors?: boolean;
  /** Parts lie one by one on the print bed (after fitting); they no longer touch at their cut faces. */
  placedOnBed?: boolean;
}
export type SplitOutput = SplitResult | FileSplitResult;

export const getSplitGeometry = (sessionId: string, file: string): Promise<ArrayBuffer> =>
  isWeb() ? unavailable() : invoke<ArrayBuffer>('splitter_session_geometry', { sessionId, file });
