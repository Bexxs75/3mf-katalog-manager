import type { PaintStroke } from '../paintMesh';
import { Channel } from '@tauri-apps/api/core';
import { invoke } from '../transport';
import { listen } from '../events';
import type { CutPlane } from '../splitPlanes';
import type { ImportResultDto } from '../../types';

/** `prepare` (the catalog writes the engine's input), then the engine's `read`, `cut`, `write`. */
export type SplitStage = 'prepare' | 'read' | 'cut' | 'write';

export interface PegDiagnostic {
  objectId: number; color: number; island: number; reason: string;
  rejectionCounts: Record<string, number>; position?: [number, number, number];
  baseThicknessMm?: number; normalDeviationDeg?: number;
}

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
  /** Cross sections that crossed the edge of an "only enclosed" cut face and stayed uncut; absent or 0 = none. */
  skippedSections?: number;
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

/**
 * `objectIds`: cut only these figures (build objects) of the model; the result holds only their
 * parts. Leave it out for the whole model (and for an engine that cannot limit to figures).
 */
export function cutPlane(fileId: string, planes: CutPlane[], cap: boolean, onProgress: (p: SplitProgress) => void, objectIds?: number[]): Promise<SplitResult> {
  // Inline comparison: the build removes the Channel use from the web bundle only when it can fold the condition.
  if (import.meta.env.VITE_TARGET === 'web') return unavailable();
  const channel = new Channel<SplitProgress>();
  channel.onmessage = onProgress;
  return invoke<SplitResult>('splitter_cut_plane', { fileId, planes, cap, onProgress: channel, ...(objectIds?.length ? { objectIds } : {}) });
}

/**
 * A figure (build object) of a model as the engine names it; `plate` is 1-based. `triangles` are
 * the ones of the file (older engines leave them out).
 */
export interface SplitFigure {
  objectId: number; name: string | null; plate: number | null; triangles?: number | null;
  /** Modifiers, support blockers and enforcers the operations leave out. */
  modifierVolumes?: number | null;
  /** Negative volumes the operations take away from the figure. */
  negativeVolumes?: number | null;
}

/** The figures of the model; empty for a format with only one (STL, OBJ, ...). */
export const listSplitFigures = (fileId: string): Promise<SplitFigure[]> =>
  isWeb() ? Promise.resolve([]) : invoke<SplitFigure[]>('splitter_list_objects', { fileId });

/** One filament of a model as the engine's `describe_model` reports it. */
export interface DescribeFilament { filament: number; triangles: number; areaMm2: number; color?: string; name?: string }
/** Which model axis points up in the best orientation: `z` as built (upright), `x`/`y` turned. Older engines leave it out. */
export type DescribeAxis = 'x' | 'y' | 'z';
export interface DescribeObjectFit { fits: boolean; overshootMm: number; bestUp?: DescribeAxis; fitsUpright?: boolean }
export interface DescribeObject {
  objectId: number; name?: string; plate?: number; triangles: number;
  bboxMin: [number, number, number]; bboxMax: [number, number, number]; sizeMm: [number, number, number];
  bodies: number; watertight: boolean; filaments: DescribeFilament[]; fit?: DescribeObjectFit;
}
export interface DescribeCutPlane { origin: [number, number, number]; normal: [number, number, number] }
/** Evenly spaced planes of one object along one axis that cut it into bed-sized pieces. */
export interface DescribeSuggestion { objectId: number; axis: DescribeAxis; extentMm: number; limitMm: number; planes: DescribeCutPlane[]; complete: boolean }
export interface DescribeModelResult {
  objectCount: number; complete: boolean; objectsSkipped: number; triangles: number;
  sizeMm: [number, number, number]; bodies: number; watertight: boolean; filaments: DescribeFilament[];
  /** Missing when no printer was given. */
  fit?: { fitsAsIs: boolean; usableMm: [number, number, number]; notFitting: number[] };
  suggestions: DescribeSuggestion[]; objects: DescribeObject[];
}

/**
 * "Where to split": a read-only summary of the model and, with a printer, whether it fits the bed
 * and which planes would cut it into bed-sized parts. Computed from the sizes alone, no AI. The margin
 * is the printer's own unless given. Resolves to null where the engine does not run (web).
 */
export const describeSplitModel = (fileId: string, printerId?: string | null, marginMm?: number | null): Promise<DescribeModelResult | null> =>
  isWeb() ? Promise.resolve(null) : invoke<DescribeModelResult>('splitter_describe_model', { fileId, printerId: printerId ?? null, marginMm: marginMm ?? null });

/** Memory the computer has free in bytes; null where the app cannot tell (web, systems other than Linux). */
export const getSplitterMemoryAvailable = (): Promise<number | null> =>
  isWeb() ? Promise.resolve(null) : invoke<number | null>('splitter_memory_available');

export const cancelSplit = (): Promise<void> => (isWeb() ? Promise.resolve() : invoke<void>('splitter_cancel'));

export const discardSplit = (sessionId: string): Promise<void> =>
  isWeb() ? Promise.resolve() : invoke<void>('splitter_discard', { sessionId });

/** The results the window still shows or uses: they stay kept, every other result of the window may be evicted. */
export const keepSplitSessions = (sessionIds: string[]): Promise<void> =>
  isWeb() ? Promise.resolve() : invoke<void>('splitter_keep_sessions', { sessionIds });

/** Where and under which names a save goes; the save dialog fills it in. */
export interface SaveTarget {
  /** File name without extension; one file is `<name>.3mf`, several `<name>_Teil01.3mf`, … */
  name: string;
  /** Folder to write into: the original's folder, a catalog folder or one picked in the folder dialog. */
  folder: string;
  /** What each chosen part is (one per index, e.g. its colour): several files are then `<name> – <label>.3mf`. */
  labels?: string[];
}

export interface SaveCatalogOptions extends SaveTarget {
  linkOriginal: boolean;
  /** Name of a new parts bundle (ignored when the original already is in a bundle). */
  bundleName?: string;
}

export const saveSplitToCatalog = (sessionId: string, indices: number[], format: PartFormat, options: SaveCatalogOptions): Promise<SavedParts> =>
  isWeb() ? unavailable() : invoke<SavedParts>('splitter_save_to_catalog', {
    sessionId, indices, format, linkOriginal: options.linkOriginal, name: options.name || null, folder: options.folder, bundleName: options.bundleName || null,
    ...(options.labels?.length ? { labels: options.labels } : {}),
  });

export const exportSplitParts = (sessionId: string, indices: number[], format: PartFormat, target: SaveTarget): Promise<SavedParts | null> =>
  isWeb() ? unavailable() : invoke<SavedParts | null>('splitter_export_parts', { sessionId, indices, format, name: target.name || null, folder: target.folder, ...(target.labels?.length ? { labels: target.labels } : {}) });

/** What a save would write, without writing anything (`splitter_plan_save`). */
export interface SavePlan {
  folder: string;
  defaultFolder: string;
  originalFile: string;
  fileNames: string[];
  /** Names of `fileNames` that already exist in the folder. */
  taken: string[];
  /** A free name to offer instead, while some names are taken. */
  suggestion: string | null;
  /** One of the taken names is the original model itself. */
  hitsOriginal: boolean;
  /** The bundle the original already belongs to; the parts join it. */
  existingBundle: string | null;
}

export const planSplitSave = (sessionId: string, indices: number[], format: PartFormat, name: string, folder: string | null, labels?: string[]): Promise<SavePlan> =>
  isWeb() ? unavailable() : invoke<SavePlan>('splitter_plan_save', { sessionId, indices, format, name: name || null, folder, ...(labels?.length ? { labels } : {}) });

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
  /** Row-vector 3MF transform model -> bed of a part that lies on the bed (after fitting). */
  placement?: number[];
}

export interface AnalyzeColorsResult {
  objects: {
    objectId: number;
    islandCount: number;
    /** `color`/`name`: the project's own filament colour and name (engines with `color_split.parts`). */
    filaments?: { filament: number; islands: number; areaMm2: number; color?: string; name?: string }[];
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
type V3 = [number, number, number];
/** The engine's cut plan of one object, in model coordinates (the fields the window uses). */
export interface FitPlan {
  partCount: number; allFit: boolean;
  cuts: { index: number; node: number; plane: { point: V3; normal: V3 } }[];
  /** The cut tree: a node is cut by `cut` into its children; `side` A lies behind that cut's normal. */
  nodes: { id: number; parent: number | null; side: 'A' | 'B' | null; cut: number | null; part: number | null; centroid: V3 }[];
  parts: { index: number; node: number; fits: boolean;
    /**
     * bed = rotation · p + translation; the part covers `footprint` × `height` on the bed from
     * `position`. `plate`: build plate (all plates share the bed coordinates). `tilted`: it does
     * not lie flat on a large face, because it only fits the printer that way.
     */
    placement: { rotation: number[][]; translation?: V3; position?: [number, number]; footprint: [number, number]; height: number; tilted?: boolean; plate?: number } | null }[];
  faces: { number: number; areaMm2: number; normal: V3; labels: { label: string; part: number; areaMm2?: number }[] }[];
}
/** Connectors planned on the parts of a fit plan; `error` is the engine's reason they do not work. */
export interface FitConnectorPlan {
  pairs: { capA: string; capB: string; points: V3[]; normal: V3 }[];
  error?: string;
  errorPart?: number;
}
export interface FitResult {
  runId: string;
  alreadyFits: boolean;
  parts: number;
  plans: { objectId: number; plan: FitPlan }[];
  files: (ConnectorSourcePart & { placement: number[]; plate?: number; caps: (CapInfo & { label: string })[] })[];
  connectors?: FitConnectorPlan;
  /** Build plates the parts are arranged on; parts on a plate never overlap. */
  plates?: number;
}
export interface CheckMeshResult {
  objects: { objectId: number; report: {
    holes: unknown[]; open_edges: { count: number }; parts: unknown[]; partCount?: number;
    self_intersections: { count: number } | null; watertight: boolean;
  } }[];
}
export interface IslandConnection {
  objectId: number; color: number; island: number; kind: 'peg' | 'rebate' | 'rib' | 'none'; reason?: string; accessCheck?: 'a' | 'b';
}
export interface SplitOpArgs {
  /** `mergeBelowMm2`: islands below this area take their neighbour's colour (`color_split.parts`). */
  analyze_colors: { mergeBelowMm2?: number; input?: string };
  /** `input`: a file of a result (`session:<id>/<file>`); without it the opened model. */
  check_mesh: { objectId?: number; input?: string };
  /** `interlock` and its key sizes only with `color_split.interlock`, `mergeBelowMm2` only with `color_split.parts`. */
  /**
   * `layer` (only with `color_split.layer`): every colour a solid of `layerDepthMm` under its painted surface, one file per
   * colour (`grouping: 'island'`: every solid its own file); walls that would keep less than `minWallMm` go to the colour
   * as a whole, solids below `minPartVolumeMm3` to their neighbour. `input`: a file of a result (`session:<id>/<file>`).
   */
  color_split: { selection: { kind: 'all' } | { kind: 'color'; filament: number }; method: 'patch' | 'interlock' | 'layer'; inlayDepthMm?: number; mergeInverted?: boolean;
    keyDepthMm?: number; keyClearanceMm?: number; mergeBelowMm2?: number;
    lateralClearanceMm?: number; depthClearanceMm?: number;
    connection?: 'auto' | 'pegs' | 'rebate' | 'ribs' | 'none'; ribCount?: number; ribSpacingMm?: number; ribWidthMm?: number; ribThicknessMm?: number; ribReachMm?: number; ribClearanceMm?: number; lipMm?: number; rebateWidthMm?: number; rebateClearanceMm?: number;
    pegs?: boolean; pegDiameterMm?: number; pegLengthMm?: number; pegClearanceMm?: number; pegSpacingMm?: number;
    layerDepthMm?: number; minWallMm?: number; minPartVolumeMm3?: number; grouping?: 'color' | 'island'; input?: string };
  smooth_paint: { strength: number; maxMoveMm?: number; method?: 'laplace' | 'taubin' };
  /** Replays the paint strokes on the full model and writes a new 3MF; `filaments` sets or adds slot colours. */
  paint_apply: { strokes: PaintStroke[]; filaments: { filament: number; color: string }[] };
  /** `partGapMm`: gap between parts on a plate; the engine keeps at least `MIN_PART_GAP_MM`. */
  plan_fit: { printerId: string; marginMm?: number; options: { orientation: 'free' | 'fixed'; partGapMm?: number }; connectors?: Omit<SplitOpArgs['add_connectors'], 'parts' | 'pairs' | 'printerId' | 'marginMm' | 'upright' | 'partGapMm'> };
  /** `projectParts`: 3MF parts even for an STL model (connectors need them). */
  fit_to_printer: Omit<SplitOpArgs['plan_fit'], 'connectors'> & { projectParts?: boolean };
  repair_mesh: { holeFill: 'all' | 'none'; minPartVolume: number | null; input?: string };
  simplify_mesh: { keepPercent: number };
  add_connectors: {
    /** Every part of the result; a pair takes side A from the part holding `capA`. */
    parts: { input: string; partId: string; objectId?: number | null; caps: CapInfo[]; placement?: number[] }[];
    pairs: { capA: string; capB: string }[];
    spec: { shape: 'none' | 'triangular_prism' | 'cylinder' | 'cuboid'; peg: 'partial' | 'body'; sizeMm: number; lengthMm: number; clearanceMm: number; axialClearanceMm?: number };
    count: { kind: 'area'; cm2: number } | { kind: 'fixed'; count: number };
    minWallMm: number; minSpacingMm: number;
    rim?: { widthMm: number; heightMm: number; edgeDistanceMm: number; clearanceMm: number; axialClearanceMm: number };
    /** Parts with a placement are laid on this printer's bed again; `upright` keeps them standing. */
    printerId?: string; marginMm?: number; upright?: boolean;
    /** Gap between parts and dowels on a plate when they are laid out again. */
    partGapMm?: number;
    /** Only with an engine that reports `connector_tilt`: tilted connectors (not for the rim). Absent = straight. `tiltDeg` absent = the engine picks the angle (0-45). */
    axis?: 'tilted'; tiltDeg?: number;
  };
  /** Same checks as add_connectors; answers with the positions and writes nothing. */
  plan_connectors: SplitOpArgs['add_connectors'];
}
export interface SplitOpResults {
  analyze_colors: AnalyzeColorsResult;
  check_mesh: CheckMeshResult;
  /** `role`, `solids`, `minThicknessMm`, `thinAreaMm2`, `modelThinAreaMm2` and `mergedSmall` only from the method `layer`;
   * `modelThinAreaMm2` is the share of `thinAreaMm2` where the model itself is that thin. */
  color_split: { runId: string; parts: { file: string; partId: string; objectId: number; objectName?: string; filament: number; color?: string; name?: string; caps?: CapInfo[];
    volumeMm3?: number; role?: 'base' | 'color'; solids?: number; minThicknessMm?: number; thinAreaMm2?: number; modelThinAreaMm2?: number }[];
    cuts: { cutId: string; partA: string; partsB: string[] }[]; warnings: string[];
    ribsPlaced?: number; ribsIslandsWithout?: number; addedVolume?: number; removedVolume?: number; rebatesPlaced?: number; connectionByIsland?: IslandConnection[];
    pegsPlaced?: number; pegsIslandsWithout?: number; pegDiagnostics?: PegDiagnostic[];
    warningDetails?: { code: string; objectId: number; reason: string }[]; mergedSmall?: number };
  smooth_paint: { runId: string; file: string; objects: { objectId: number }[] };
  paint_apply: { runId: string; file: string; objects: { objectId: number; triangles: number; filaments: { filament: number; areaMm2: number }[] }[];
    filaments: { filament: number; color: string }[]; warnings: string[] };
  plan_fit: FitResult;
  fit_to_printer: FitResult;
  repair_mesh: { files: string[]; objects: { objectId: number }[] };
  simplify_mesh: SplitOpResults['repair_mesh'];
  add_connectors: { parts: { file: string; objectId: number | null; dowel: boolean; watertight: boolean; volumeMm3: number; placement?: number[]; plate?: number }[] };
  plan_connectors: { pairs: { capA: string; capB: string; points: [number, number, number][]; normal: [number, number, number]; axis?: [number, number, number]; tiltDeg?: number }[] };
}
export type SplitOp = keyof SplitOpArgs;
export interface SplitFileInfo { file: string; triangles: number; sizeMm: [number, number, number] }
export interface SplitOpResponse<T> { sessionId: string | null; result: T; files: string[]; fileInfo?: SplitFileInfo[] }

/** `objectIds`: as for {@link cutPlane}; the catalog applies them to the opened model only. */
export function runSplitOp<O extends SplitOp>(fileId: string, op: O, args: SplitOpArgs[O], onProgress: (p: SplitProgress) => void, objectIds?: number[]): Promise<SplitOpResponse<SplitOpResults[O]>> {
  // Inline comparison: the build removes the Channel use from the web bundle only when it can fold the condition.
  if (import.meta.env.VITE_TARGET === 'web') return unavailable();
  const channel = new Channel<SplitProgress>();
  channel.onmessage = onProgress;
  return invoke('splitter_run', { fileId, op, args, onProgress: channel, ...(objectIds?.length ? { objectIds } : {}) });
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
  /** After fitting: the plan and printer, so connectors can lay the parts on the same bed again. */
  fit?: FitSource;
  /** Parts on the bed: the build plate of each file (by name); the preview sets plates side by side. */
  plates?: Record<string, number>;
  /** After a colour split: the filament of each file (by name), with the project's colour and name. */
  partColors?: Record<string, PartColor>;
  /** Text keys of notes about the result (what the engine left out or could not do). */
  notes?: string[];
  connections?: IslandConnection[];
  ribs?: { placed: number; islandsWithout: number };
  pegs?: { placed: number; islandsWithout: number; diagnostics?: PegDiagnostic[] };
  /** Per-colour preview/engine differences, kept as data so the result follows the UI language. */
  paintDifferences?: { filament: number; color: string; name?: string; previewMm2: number; appliedMm2: number }[];
  /** After a split into colour layers: what each file (by name) holds. */
  partDetails?: Record<string, PartDetail>;
  /** What each file (by name) is, for the list and the file names: "Colour 3 (red)". */
  labels?: Record<string, string>;
  /** The smallest wall the parts were checked against, mm. */
  minWallMm?: number;
}
export interface PartColor { filament: number; color?: string; name?: string }
/** A file of colour layers: base or colour, its volume, separate solids and thinnest spot (of all its objects). */
export interface PartDetail { role: 'base' | 'color'; volumeMm3: number; solids: number; minThicknessMm?: number; thinAreaMm2?: number;
  /** Colour parts: every object's part with its thinnest spot and whether the model itself is that thin there (more than half of the thin area). */
  bodies?: ThinBody[] }
export interface ThinBody { name: string; minThicknessMm: number; model: boolean }
export interface FitSource { result: FitResult; printerId: string; marginMm: number; upright: boolean; partGapMm?: number }
/** The smallest gap the engine keeps between two parts on a plate, mm (splitter_fit::arrange). */
export const MIN_PART_GAP_MM = 1;

/** The build plate of every placed file by name, or nothing when no file lies on a bed. */
export function platesOf(files: { file: string; placement?: number[] | null; plate?: number }[] | undefined): Record<string, number> | undefined {
  const placed = (files ?? []).filter(f => f.placement);
  return placed.length ? Object.fromEntries(placed.map(f => [f.file, f.plate ?? 0])) : undefined;
}
export type SplitOutput = SplitResult | FileSplitResult;

/** Triangles the splitter's 3D view draws at most; larger models and results come simplified. */
export const SPLIT_VIEW_TRIANGLES = 1_500_000;

/** One file of a session; `budget` is its share of the view's triangles (above it, it comes simplified). */
export const getSplitGeometry = (sessionId: string, file: string, budget?: number): Promise<ArrayBuffer> =>
  isWeb() ? unavailable() : invoke<ArrayBuffer>('splitter_session_geometry', budget === undefined ? { sessionId, file } : { sessionId, file, budget });

/** The model to split, simplified for the view when it is large; the cut itself reads the original. */
export const getSplitterModelGeometry = (fileId: string): Promise<ArrayBuffer> =>
  isWeb() ? unavailable() : invoke<ArrayBuffer>('splitter_model_geometry', { fileId });

/** How far the AI may see the picture of the 3D view: not at all, until the app ends, or always (remembered). */
export type AiPreviewMode = 'off' | 'session' | 'always';
/**
 * AI access (MCP) of the splitter. `enabled` means the channel runs right now; `remembered` is the user's switch, which
 * stays on across starts: "on but not reachable" is `remembered && !enabled`, with `startError` (an error code) saying why.
 */
export interface AiStatus {
  enabled: boolean; connections: number; bridgeDir: string | null; mcpProgram: string | null; modelOffered: boolean;
  remembered: boolean; previewMode: AiPreviewMode; startError: string | null;
}
/** `waiting` is a chain step whose predecessor is not done yet: it cannot be approved. */
export type AiProposalState = 'waiting' | 'pending' | 'approved' | 'running' | 'done' | 'failed' | 'rejected';
export type AiProposalKind = 'cut' | 'fit' | 'connectors' | 'repair' | 'color_split' | 'paint' | 'simplify';
/** The printer of a proposal as the app resolves it from the catalog. */
export interface AiPrinterReview {
  name: string; bedShape: 'rect' | 'circle';
  bedWidthMm: number | null; bedDepthMm: number | null; bedDiameterMm: number | null;
  heightMm: number; marginMm: number; keepOuts: number;
}
/**
 * What an approved proposal will run, resolved by the app itself (no word of the AI in here). Approving sends `digest`
 * back; when anything changed meanwhile the app refuses with `splitterAiReviewChanged` and the proposal is shown again.
 */
export interface AiProposalReview {
  modelName: string | null; steps: Record<string, unknown>[]; objects: number[]; runParts: number | null;
  printer: AiPrinterReview | null; printerMissing: boolean; digest: string;
}
/** One step the connected AI proposes. `title` and `rationale` are the AI's own words: show them as plain text only. */
export interface AiProposal {
  id: string; state: AiProposalState; kind: AiProposalKind; fileId: string;
  review: AiProposalReview; title: string | null; rationale: string | null; failure: string | null;
  /** The proposal this step waits for (or waited for) in a chain. */
  after: string | null;
  connected: boolean; sessionId: string | null;
}
/** What an approved proposal produced; the same shape the window gets from a tool run. */
export interface AiRunResult { sessionId: string | null; result: unknown; files: string[]; fileInfo?: SplitFileInfo[] }

const noAiStatus: AiStatus = { enabled: false, connections: 0, bridgeDir: null, mcpProgram: null, modelOffered: false, remembered: false, previewMode: 'off', startError: null };

export const getAiStatus = (): Promise<AiStatus> =>
  isWeb() ? Promise.resolve(noAiStatus) : invoke<AiStatus>('splitter_ai_status');

export const setAiEnabled = (enabled: boolean): Promise<AiStatus> =>
  isWeb() ? unavailable() : invoke<AiStatus>('splitter_ai_set_enabled', { enabled });

export const setAiPreview = (mode: AiPreviewMode): Promise<AiStatus> =>
  isWeb() ? unavailable() : invoke<AiStatus>('splitter_ai_set_preview', { mode });

/** Tells the app which model the window shows, so a connected AI may read it; `null` withdraws it. */
export const offerAiModel = (fileId: string | null): Promise<void> =>
  isWeb() ? Promise.resolve() : invoke<void>('splitter_ai_offer_model', { fileId });

export const listAiProposals = (): Promise<AiProposal[]> =>
  isWeb() ? Promise.resolve([]) : invoke<AiProposal[]>('splitter_ai_proposals');

/** Approves exactly the reviewed state the window showed (`reviewDigest`, see {@link AiProposalReview}). */
export function approveAiProposal(proposalId: string, reviewDigest: string, onProgress: (p: SplitProgress) => void): Promise<AiRunResult> {
  // Inline comparison: the build removes the Channel use from the web bundle only when it can fold the condition.
  if (import.meta.env.VITE_TARGET === 'web') return unavailable();
  const channel = new Channel<SplitProgress>();
  channel.onmessage = onProgress;
  return invoke<AiRunResult>('splitter_ai_approve', { proposalId, reviewDigest, onProgress: channel });
}

export const rejectAiProposal = (proposalId: string): Promise<void> =>
  isWeb() ? unavailable() : invoke<void>('splitter_ai_reject', { proposalId });

export const dismissAiProposal = (proposalId: string): Promise<void> =>
  isWeb() ? unavailable() : invoke<void>('splitter_ai_dismiss', { proposalId });

/** The full result of a finished proposal, also after the window was closed and opened again; the window takes over the session. */
export const openAiResult = (proposalId: string): Promise<AiRunResult> =>
  isWeb() ? unavailable() : invoke<AiRunResult>('splitter_ai_open_result', { proposalId });

/** Cancels the running (or just approved) run of this proposal, and no other job. */
export const cancelAiRun = (proposalId: string): Promise<void> =>
  isWeb() ? unavailable() : invoke<void>('splitter_ai_cancel', { proposalId });

/** Calls `onChange` whenever the AI list or the connection count changed; resolves to the function that stops listening. */
export const onAiChanged = (onChange: () => void): Promise<() => void> =>
  isWeb() ? Promise.resolve(() => {}) : listen('splitter-ai-changed', onChange);

/** The app asks for a picture of the 3D view (an AI called `get_preview`); answer with {@link replyAiPreview}. */
export interface AiPreviewRequest { requestId: string; fileId: string }

/** Calls `onRequest` for every request for a picture; resolves to the function that stops listening. */
export const onAiPreviewRequest = (onRequest: (request: AiPreviewRequest) => void): Promise<() => void> =>
  isWeb() ? Promise.resolve(() => {}) : listen<AiPreviewRequest>('splitter-ai-preview-request', event => onRequest(event.payload));

/** The window's answer to a request: the PNG as base64 (no `data:` prefix), or `null` when it has none to give. */
export const replyAiPreview = (requestId: string, pngBase64: string | null): Promise<void> =>
  isWeb() ? Promise.resolve() : invoke<void>('splitter_ai_preview_reply', { requestId, pngBase64 });

/** One colour of the palette the splitter paints with (the filament number as the slicer counts it). */
export interface AiPaletteSlot { filament: number; color: string; name?: string }

/**
 * Tells the app which colours the window paints with: the chosen printer's loaded spools, or none.
 * A connected AI sees the same numbers and colours; its open paint proposals made with another palette become void.
 */
export const setAiPalette = (printerId: string | null, slots: AiPaletteSlot[]): Promise<void> =>
  isWeb() ? Promise.resolve() : invoke<void>('splitter_ai_set_palette', { printerId, slots });
