import { useCallback, useEffect, useId, useMemo, useRef, useState, type MutableRefObject } from 'react';
import { useT } from '../i18n/LanguageContext';
import type { Translations } from '../i18n/types';
import { displayName } from '../lib/displayName';
import { toAppError, type AppError } from '../lib/errors';
import { decodeModelGeometry, type GeometryColor, type ParsedMesh } from '../lib/parseModelGeometry';
import { getSplitterEngineInfo, type EngineInfo } from '../lib/api/addons';
import {
  cancelAiRun, cancelSplit, cutPlane, discardSplit, exportSplitParts, keepSplitSessions, getSplitterModelGeometry, listSplitFigures, offerAiModel, onAiPreviewRequest, replyAiPreview, saveSplitToCatalog,
  type PartFormat, type SavedParts, type SplitFigure, type SplitProgress, type SplitOutput,
} from '../lib/api/splitter';
import { FIGURE_COMMANDS, chosenBox, figureOfMesh, figureRows, pickFigure, scopeIds } from '../lib/splitFigures';
import type { LeaveGuard, SplitterControl, SplitterGuardState } from '../lib/splitterGuard';
import { FEATURE_CUT_REGION, boundsOf, cutPlaneOf, defaultPlane, moveIntoBox, sizeOf, type CutPlane, type Box, type PlaneSpec } from '../lib/splitPlanes';
import { ErrorText } from '../diagnostics/ErrorText';
import { catalogActionBase, catalogActionButton } from './CatalogActionDialog';
import { SplitResultPreview } from './splitter/SplitResultPreview';
import { SplitPreview } from './splitter/SplitPreview';
import { viewIsDrawing, type PreviewCapture } from './splitter/previewCapture';
import { PlaneCutPanel, type PlaneCutSettings } from './splitter/PlaneCutPanel';
import { ColorSplitPanel, type PrintProfile } from './splitter/ColorSplitPanel';
import { PaintPanel } from './splitter/PaintPanel';
import { PaintPreview } from './splitter/PaintPreview';
import { PaintStore } from './splitter/paintStore';
import { FitPanel, type FitPreview } from './splitter/FitPanel';
import { fitPlanView } from '../lib/fitPlanView';
import { ConnectorsPanel } from './splitter/ConnectorsPanel';
import { hasConnectorFaces, type ConnectorMarker } from '../lib/connectorPlan';
import { MeshCheckPanel } from './splitter/MeshCheckPanel';
import { PartCheckPanel } from './splitter/PartCheckPanel';
import { useNumberFormat } from './splitter/useFormat';
import { SplitErrorText, skippedText } from './splitter/useSplitOperation';
import { SplitResultPanel, initialSelection } from './splitter/SplitResultPanel';
import { SplitSaveDialog, type SaveChoice } from './splitter/SplitSaveDialog';
import { SplitToolTiles, TASKS } from './splitter/SplitTaskTiles';
import { ToolActionContext, type Tool, type ToolActionRegistry } from './splitter/ToolAction';
import { FigurePicker } from './splitter/FigurePicker';
import { AiProposalsPanel } from './splitter/AiProposalsPanel';
import { MemoryWarning } from './splitter/MemoryWarning';
import { VolumesNotice } from './splitter/VolumesNotice';
import { FigureScopeContext } from './splitter/FigureScope';
import { Icon } from './Icon';
import { WoTeilen, type WhereTarget } from './splitter/WoTeilen';
import { hasBuildVolume } from '../lib/planeDrag';
import { listPrinters } from '../lib/api/printers';
import type { Printer } from '../types';

function CutErrorText({ error }: { error: AppError }) {
  const t = useT();
  const key = error.message === 'splitterFailed' ? error.params?.[0] : undefined;
  if (key !== 'splitterErrNoEnclosedSection' && key !== 'splitterErrNothingToCut') {
    return <SplitErrorText error={error} />;
  }
  // Older engines can send a count with the original message. Respect their key.
  const skipped = Number(error.params?.[1]);
  return <>{t(key)}{skipped > 0 && <span className="mt-2 block">{skippedText(t, skipped)}</span>}</>;
}

type Key = { [K in keyof Translations]: Translations[K] extends string ? K : never }[keyof Translations];

type Engine = { status: 'loading' } | { status: 'ready'; info: EngineInfo } | { status: 'failed'; error: AppError };
/** `triangles` are the ones drawn, `sourceTriangles` the ones of the file (the cut uses those). */
type Geometry = { status: 'loading' } | { status: 'ready'; meshes: ParsedMesh[]; palette: GeometryColor[]; filaments: GeometryColor[]; box: Box; triangles: number; sourceTriangles: number; simplified: boolean } | { status: 'failed'; error: AppError };
type Phase =
  | { kind: 'setup' }
  | { kind: 'running'; progress: SplitProgress | null }
  | { kind: 'failed'; error: AppError }
  | { kind: 'result'; result: SplitOutput };
type Side = 'a' | 'b' | null;

const primaryButton = `${catalogActionBase} border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink,white)] hover:brightness-110`;
const overlayButton = `${catalogActionButton} shadow-sm`;
const iconButton = 'inline-flex items-center justify-center w-8 h-8 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] shadow-sm cursor-pointer hover:border-[var(--accent)] disabled:opacity-40 disabled:cursor-default focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]';

const STAGES: Record<string, Key> = { prepare: 'splitStagePrepare', read: 'splitStageRead', cut: 'splitStageCut', write: 'splitStageWrite' };
const HINTS: Record<Tool, Key> = { plane: 'splitHintPlane', color: 'splitHintColor', paint: 'splitHintPaint', fit: 'splitHintFit', connectors: 'splitHintConnectors', check: 'splitHintCheck' };

/** Changes of the plane settings closer together than this are one step for undo (a drag, a slider). */
const UNDO_MERGE_MS = 600;
const UNDO_DEPTH = 50;

/** After this long the loading note says that a large model takes a while. */
export const SLOW_LOAD_MS = 8_000;
/** After this long loading counts as failed (with a way to try again) instead of spinning on. */
export const LOAD_TIMEOUT_MS = 3 * 60_000;
/** Triangles the splitter reads at most (the backend's SPLITTER_SOURCE_TRIANGLES). */
const MAX_SOURCE_TRIANGLES = 10_000_000;

interface Props {
  fileId: string;
  /** File name of the model the splitter was opened for. */
  modelName: string;
  /** Catalog picture of the model for the chip, when there is one. */
  modelImage?: string | null;
  /** "Change model": the area opens its picker and asks before anything would be lost. */
  onChangeModel?: () => void;
  /** New catalog models were made from the parts. */
  onSaved?: (saved: SavedParts) => void;
  /** The area reads this to save or cancel before it switches model or leaves. */
  controlRef?: MutableRefObject<SplitterControl | null>;
  /** Tells the area what would be lost on leaving (running calculation, unsaved result). */
  onGuardChange?: (state: SplitterGuardState) => void;
  /** Asked before an unsaved result is left for the settings (Esc, back button, tool tiles); without it the way back is silent. */
  onLeaveRequest?: LeaveGuard;
  /** After saving to the catalog: show the new models there. */
  onShowInCatalog?: (fileIds: string[]) => void;
  /** Opens saved parts together in the slicer. */
  onOpenInSlicer?: (fileIds: string[]) => void;
  /** Nozzle and layer height of the model's project, for the starting values of the colour layer. */
  printProfile?: PrintProfile;
}

function UndoIcon({ flip }: { flip?: boolean }) {
  return <Icon name="restore" size={16} className={flip ? '-scale-x-100' : undefined} />;
}

/**
 * The splitter for one model: the 3D view takes the room, all controls sit in a fixed sidebar on the
 * right (model, tool tiles, the chosen tool's settings, the main button at the bottom). After a
 * calculation the result (parts, saving, connectors, check) takes the place of the settings and the
 * export sits on the 3D view. Previous sessions remain available for connectors until it unmounts.
 */
/** One label per chosen file when the result names its files (colour parts), else nothing. */
function saveLabels(result: SplitOutput, indices: number[]): string[] | undefined {
  if (!('files' in result) || !result.labels) return undefined;
  const labels = indices.map(index => result.labels?.[result.files[index]] ?? '');
  return labels.every(Boolean) ? labels : undefined;
}

export function SplitterWorkspace({ fileId, modelName, modelImage, onChangeModel, onSaved, controlRef, onGuardChange, onLeaveRequest, onShowInCatalog, onOpenInSlicer, printProfile }: Props) {
  const t = useT();
  const num = useNumberFormat();
  const id = useId();
  const [engine, setEngine] = useState<Engine>({ status: 'loading' });
  const [geometry, setGeometry] = useState<Geometry>({ status: 'loading' });
  const [slowLoad, setSlowLoad] = useState(false);
  const [attempt, setAttempt] = useState(0);
  // The straight cut is ready from the start: most models are split that way, and the plane shows what the tool does.
  const [tool, setTool] = useState<Tool>('plane');
  const [visited, setVisited] = useState<Set<Tool>>(() => new Set<Tool>(['plane']));
  const [checkSignal, setCheckSignal] = useState(0);
  const [toolDisabled, setToolDisabled] = useState<Partial<Record<Tool, boolean>>>({});
  const toolActions = useRef<Partial<Record<Tool, () => void>>>({});
  const registry = useMemo<ToolActionRegistry>(() => ({
    register: (id, run) => { toolActions.current[id] = run; },
    unregister: id => { delete toolActions.current[id]; },
    setDisabled: (id, disabled) => setToolDisabled(previous => previous[id] === disabled ? previous : { ...previous, [id]: disabled }),
  }), []);
  // The colour split: the chosen colour ('all' or a filament) and the one under the pointer, shared with the preview.
  const [colorSelection, setColorSelection] = useState('all');
  const [colorHover, setColorHover] = useState<number | null>(null);
  const [highlighted, setHighlighted] = useState<number | null>(null);
  const [connectorMarkers, setConnectorMarkers] = useState<ConnectorMarker[] | null>(null);
  const [fitPreview, setFitPreview] = useState<FitPreview | null>(null);
  // "Where to split?": the printer the splitter works with (the first sized one until the fit tool picks another) and the planes it suggests.
  const [printers, setPrinters] = useState<Printer[] | null>(null);
  const [fitPrinterId, setFitPrinterId] = useState<string | null>(null);
  const [planeEdited, setPlaneEdited] = useState(false);
  const [wherePreview, setWherePreview] = useState<PlaneSpec[] | null>(null);
  const lastSuggestion = useRef<string | null>(null);
  // Other suggested planes than before are drawn again, even after the straight cut was edited.
  const showSuggestion = useCallback((planes: PlaneSpec[] | null) => {
    if (planes) {
      const key = JSON.stringify(planes);
      if (lastSuggestion.current !== null && lastSuggestion.current !== key) setPlaneEdited(false);
      lastSuggestion.current = key;
    }
    setWherePreview(planes);
  }, []);
  // The planes of the AI's open cut proposals: drawn like the user's own until the proposal is settled.
  const [aiPlanes, setAiPlanes] = useState<CutPlane[]>([]);
  const [resultSpread, setResultSpread] = useState(0);
  const [only, setOnly] = useState<Side>(null);
  const sourceChosen = useRef<Set<number>>(new Set());
  const sourcePlanes = useRef<CutPlane[]>([]);
  const [settings, setSettings] = useState<PlaneCutSettings | null>(null);
  const history = useRef<{ past: PlaneCutSettings[]; future: PlaneCutSettings[]; at: number }>({ past: [], future: [], at: 0 });
  const [phase, setPhase] = useState<Phase>({ kind: 'setup' });
  const [operationBusy, setOperationBusy] = useState(false);
  const [lastResult, setLastResult] = useState<SplitOutput | null>(null);
  const [chosen, setChosen] = useState<Set<number>>(new Set());
  // The save dialog is open for the catalog or for an export; `done` answers the caller (button or leave guard).
  const [saveDialog, setSaveDialog] = useState<{ target: 'catalog' | 'export'; done: (saved: boolean) => void; askConnectors: boolean } | null>(null);
  const [link, setLink] = useState(true);
  const [format, setFormat] = useState<PartFormat>('3mf');
  const [saving, setSaving] = useState<'catalog' | 'export' | null>(null);
  const [saveError, setSaveError] = useState<AppError | null>(null);
  const [saved, setSaved] = useState<SavedParts | null>(null);
  // Results whose save dialog already asked about connectors (asked once per result).
  const connectorHintShown = useRef(new Set<string>());
  const bodyRef = useRef<HTMLDivElement>(null);
  const runningRef = useRef(false);
  // The AI proposal whose approved run is going on (its job belongs to the AI's connection, not to the window).
  const aiRunRef = useRef<string | null>(null);
  const onAiRun = useCallback((id: string | null) => { aiRunRef.current = id; }, []);
  // The cancel button and closing the window reach whatever runs now: an approved AI run or the window's own job.
  const cancelRunning = useCallback(() => {
    const ai = aiRunRef.current;
    void (ai ? cancelAiRun(ai) : cancelSplit()).catch(() => {});
  }, []);
  const resultHeadingRef = useRef<HTMLHeadingElement>(null);
  const setupFocusRef = useRef<HTMLButtonElement>(null);
  const failedRef = useRef<HTMLDivElement>(null);
  const sessionsRef = useRef(new Set<string>());
  const mountedRef = useRef(true);
  // A file with several figures: which of them the tools work on (null: all), and the one pointed at.
  const [figures, setFigures] = useState<SplitFigure[]>([]);
  const [chosenFigures, setChosenFigures] = useState<Set<number> | null>(null);
  const [figureHover, setFigureHover] = useState<number | null>(null);

  useEffect(() => {
    let current = true;
    setEngine({ status: 'loading' });
    getSplitterEngineInfo().then(
      info => { if (current) setEngine({ status: 'ready', info }); },
      error => { if (current) setEngine({ status: 'failed', error: toAppError(error) }); },
    );
    return () => { current = false; };
  }, [attempt]);

  useEffect(() => {
    let current = true;
    setGeometry({ status: 'loading' });
    setSlowLoad(false);
    const slow = setTimeout(() => { if (current) setSlowLoad(true); }, SLOW_LOAD_MS);
    // The backend may still be reading when this fires; its late answer is ignored.
    const timeout = setTimeout(() => {
      if (current) setGeometry({ status: 'failed', error: { message: 'splitLoadTimeout', unexpected: false } });
      current = false;
    }, LOAD_TIMEOUT_MS);
    const settle = () => { clearTimeout(slow); clearTimeout(timeout); };
    getSplitterModelGeometry(fileId).then(buffer => {
      if (!current) return;
      settle();
      const { meshes, palette, filaments, sourceTriangles, simplified } = decodeModelGeometry(buffer);
      const box = boundsOf(meshes.map(m => m.position));
      if (!box) { setGeometry({ status: 'failed', error: { message: 'stlNothingToExport', unexpected: false } }); return; }
      const triangles = meshes.reduce((n, m) => n + m.index.length / 3, 0);
      setGeometry({ status: 'ready', meshes, palette, filaments: filaments ?? [], box, triangles, sourceTriangles: sourceTriangles ?? triangles, simplified });
      setSettings(previous => {
        if (previous) return previous;
        const plane = defaultPlane(box);
        return { planes: [plane], selectedId: plane.id, cap: true, keep: 'both', spread: 0 };
      });
    }, error => { if (current) { settle(); setGeometry({ status: 'failed', error: toAppError(error) }); } });
    return () => { current = false; settle(); };
  }, [fileId, attempt]);

  // Only an engine that can limit an operation to figures gets asked for them (older ones work on the whole file).
  const canChooseFigures = engine.status === 'ready' && FIGURE_COMMANDS.every(c => engine.info.commands.includes(c));
  useEffect(() => {
    setChosenFigures(null);
    setFigureHover(null);
    if (!canChooseFigures) { setFigures([]); return; }
    let current = true;
    listSplitFigures(fileId).then(list => { if (current) setFigures(list); }, () => { if (current) setFigures([]); });
    return () => { current = false; };
  }, [fileId, attempt, canChooseFigures]);

  // Without a printer list the model is still measured, only without a fit check.
  useEffect(() => {
    let current = true;
    listPrinters().then(rows => { if (current) setPrinters(Array.isArray(rows) ? rows : []); }, () => { if (current) setPrinters([]); });
    return () => { current = false; };
  }, []);
  const whereTarget: WhereTarget | null = useMemo(() => {
    const printer = fitPrinterId === null ? printers?.find(hasBuildVolume) : printers?.find(p => p.id === fitPrinterId);
    return printer && hasBuildVolume(printer) ? { id: printer.id, name: printer.name } : null;
  }, [printers, fitPrinterId]);

  // A connected AI may read exactly the model this window shows; it is withdrawn when the model changes or the window closes.
  useEffect(() => {
    // try/await so a failing or missing backend never breaks the window.
    const offer = async (id: string | null) => { try { await offerAiModel(id); } catch { /* AI access is optional. */ } };
    void offer(fileId);
    return () => { void offer(null); };
  }, [fileId]);

  // The 3D view hands over its picture when a connected AI asks for one and the user allowed it (the app checks that).
  // No view with WebGL, a window that is minimised or hidden, another model than the one asked for, or a failing capture: the answer is `null`, never a stale picture.
  const previewCapture = useRef<PreviewCapture | null>(null);
  useEffect(() => {
    let stop: (() => void) | null = null;
    let closed = false;
    const answer = async (requestId: string, requestedFile: string) => {
      let picture: string | null = null;
      try { picture = requestedFile === fileId && (await viewIsDrawing()) ? await (previewCapture.current?.() ?? null) : null; } catch { picture = null; }
      try { await replyAiPreview(requestId, picture); } catch { /* The app gives up after its own timeout. */ }
    };
    onAiPreviewRequest(request => { void answer(request.requestId, request.fileId); }).then(
      un => { if (closed) un(); else stop = un; },
      () => { /* AI access is optional. */ },
    );
    return () => { closed = true; stop?.(); };
  }, [fileId]);

  // A session nobody saved is deleted when the splitter closes.
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (runningRef.current) cancelRunning();
      // Also releases results the window got but never showed (an intermediate step of a tool).
      void keepSplitSessions([]).catch(() => {});
      for (const session of sessionsRef.current) void discardSplit(session).catch(() => {});
    };
  }, [cancelRunning]);

  /** Every change of the plane settings (form or drag in the preview) can be undone. */
  const changeSettings = useCallback((next: PlaneCutSettings) => {
    setPlaneEdited(true);
    setSettings(previous => {
      if (previous && previous !== next) {
        const h = history.current;
        const now = Date.now();
        // Each call of the updater sees the same `previous`; only the first one of a burst records it.
        if (now - h.at > UNDO_MERGE_MS && h.past[h.past.length - 1] !== previous) h.past = [...h.past.slice(-(UNDO_DEPTH - 1)), previous];
        h.at = now;
        h.future = [];
      }
      return next;
    });
  }, []);
  const undo = () => {
    const h = history.current;
    const previous = h.past[h.past.length - 1];
    if (!previous || !settings) return;
    h.past = h.past.slice(0, -1);
    h.future = [settings, ...h.future];
    h.at = 0;
    setSettings(previous);
  };
  const redo = () => {
    const h = history.current;
    const next = h.future[0];
    if (!next || !settings) return;
    h.future = h.future.slice(1);
    h.past = [...h.past, settings];
    h.at = 0;
    setSettings(next);
  };

  const meshes = geometry.status === 'ready' ? geometry.meshes : null;
  // The painting lives as long as the model is open: switching tools keeps it.
  const paintStore = useMemo(() => (geometry.status === 'ready' ? new PaintStore(geometry.meshes, geometry.palette, geometry.box, geometry.filaments) : null), [geometry]);
  const figureRowsList = useMemo(() => (meshes ? figureRows(figures, meshes, n => t('splitFigureUnnamed').replace('{0}', String(n))) : []), [figures, meshes, t]);
  const ofMesh = useMemo(() => (meshes ? figureOfMesh(meshes) : []), [meshes]);
  const figureChoice = figureRowsList.length ? chosenFigures : null;
  // The whole model for the view; the chosen figures for the planes and everything they measure.
  const viewBox = geometry.status === 'ready' ? geometry.box : null;
  const box = useMemo(() => (meshes && viewBox ? chosenBox(meshes, figureChoice, viewBox) : null), [meshes, viewBox, figureChoice]);
  const scope = useMemo(() => scopeIds(figureRowsList, figureChoice), [figureRowsList, figureChoice]);
  const scopeKey = scope?.join(',') ?? 'all';
  const chooseFigures = (next: Set<number> | null) => {
    if (!meshes || !viewBox || !box) return;
    const to = chosenBox(meshes, figureRowsList.length ? next : null, viewBox);
    // The planes keep their place relative to the figures (the middle stays the middle).
    setSettings(previous => previous && { ...previous, planes: previous.planes.map(p => moveIntoBox(p, box, to)) });
    setChosenFigures(next);
    setFitPreview(null);
  };
  // A cut face is sent (and drawn) only for an engine that lists `cut_region`; an older one would ignore it and cut everything.
  const canRegion = engine.status === 'ready' && (engine.info.features ?? []).includes(FEATURE_CUT_REGION);
  const cutPlanes = useMemo(() => (settings && box ? settings.planes.map(p => cutPlaneOf(p, box, canRegion)) : []), [settings, box, canRegion]);
  // A late or refreshed suggestion must not override an edited straight cut.
  const wherePlanes = useMemo(() => (!planeEdited && wherePreview && box ? wherePreview.map(p => cutPlaneOf(p, box)) : null), [planeEdited, wherePreview, box]);
  const takeOverPlanes = (planes: PlaneSpec[]) => {
    if (!settings || !planes.length) return;
    changeSettings({ ...settings, planes, selectedId: planes[0].id });
    selectTool('plane');
  };
  const selectedIndex = settings ? Math.max(0, settings.planes.findIndex(p => p.id === settings.selectedId)) : 0;
  const canCut = engine.status === 'ready' && engine.info.commands.includes('cut_plane');
  const canDescribe = engine.status === 'ready' && engine.info.commands.includes('describe_model');
  const canTilt = engine.status === 'ready' && (engine.info.features ?? []).includes('connector_tilt');
  const canInterlock = engine.status === 'ready' && engine.info.commands.includes('color_split.interlock');
  const canColorParts = engine.status === 'ready' && engine.info.commands.includes('color_split.parts');
  const canPaint = engine.status === 'ready' && engine.info.commands.includes('paint_apply');
  const canLayerRibs = engine.status === 'ready' && engine.info.commands.includes('color_split.layer_ribs');
  const canLayerRebate = engine.status === 'ready' && engine.info.commands.includes('color_split.layer_rebate');
  const canLayerPegs = engine.status === 'ready' && engine.info.commands.includes('color_split.layer_pegs');
  const canLayerClearance = engine.status === 'ready' && engine.info.commands.includes('color_split.layer_clearance');
  const canColorLayer = engine.status === 'ready' && engine.info.commands.includes('color_split.layer');
  const paintable = /\.3mf$/i.test(modelName);
  const running = phase.kind === 'running' || operationBusy;
  runningRef.current = running;
  // Parts on the bed after fitting can take connectors when the fit plan and printer came along.
  const fitSource = lastResult && 'files' in lastResult ? lastResult.fit : undefined;
  const connectorsLocked = !lastResult || ('files' in lastResult && !!lastResult.placedOnBed && !fitSource);
  // A fit plan is shown on the model itself: every part in its colour, the connectors on its faces.
  const planned = tool === 'fit' ? fitPreview?.result : tool === 'connectors' ? fitSource?.result : undefined;
  const plannedView = useMemo(() => (planned ? fitPlanView(planned) : null), [planned]);
  // The plan's parts as they will lie on the bed (default), or where they sit in the model.
  const [fitOnBed, setFitOnBed] = useState(true);
  const onBed = fitOnBed && !!plannedView?.bedBox;
  const plannedMarkers = tool === 'fit' ? fitPreview?.markers : connectorMarkers;

  // The app keeps every result the window still names (the shown one and the source of connector variants) and may
  // evict the others. Not while a job runs: its result is kept by the app until the window has it.
  const shownSession = phase.kind === 'result' ? phase.result.sessionId : null;
  const sourceSession = lastResult?.sessionId ?? null;
  useEffect(() => {
    if (running) return;
    const named = [...new Set([shownSession, sourceSession])].filter((id): id is string => !!id);
    void keepSplitSessions(named).catch(() => {});
  }, [shownSession, sourceSession, running]);

  const toolsBlocked = engine.status === 'failed';
  const retry = useCallback(() => { setupFocusRef.current?.focus(); setAttempt(n => n + 1); }, []);

  const startCut = () => {
    if (!settings || !canCut) return;
    setSaved(null);
    setSaveError(null);
    setPhase({ kind: 'running', progress: null });
    // The figures go along only when some are left out: the whole model is cut as before.
    const figures: [number[]] | [] = scope ? [scope] : [];
    cutPlane(fileId, cutPlanes, settings.cap, progress => setPhase(p => (p.kind === 'running' ? { kind: 'running', progress } : p)), ...figures).then(result => {
      if (!mountedRef.current) { void discardSplit(result.sessionId).catch(() => {}); return; }
      sessionsRef.current.add(result.sessionId);
      setLastResult(result);
      sourcePlanes.current = cutPlanes;
      sourceChosen.current = initialSelection(result.parts, settings.keep, cutPlanes.every(p => p.region));
      setChosen(sourceChosen.current);
      setHighlighted(null);
      setPhase({ kind: 'result', result });
      requestAnimationFrame(() => resultHeadingRef.current?.focus());
    }, error => {
      if (!mountedRef.current) return;
      const appError = toAppError(error);
      // A cancel goes back to the settings without an error.
      setPhase(appError.message === 'cancelled' ? { kind: 'setup' } : { kind: 'failed', error: appError });
      requestAnimationFrame(() => setupFocusRef.current?.focus());
    });
  };

  const acceptResult = useCallback((result: SplitOutput) => {
    sessionsRef.current.add(result.sessionId);
    if (!('files' in result && result.withConnectors)) {
      setLastResult(result);
      sourcePlanes.current = [];
      sourceChosen.current = 'files' in result ? new Set(result.files.map((_, index) => index)) : initialSelection(result.parts, 'both');
    }
    setHighlighted(null);
    setChosen('files' in result ? new Set(result.files.map((_, index) => index)) : initialSelection(result.parts, 'both'));
    setSaved(null); setSaveError(null);
    setPhase({ kind: 'result', result });
    requestAnimationFrame(() => resultHeadingRef.current?.focus());
  }, []);

  const backToSettings = () => {
    if (phase.kind === 'result' && !('files' in phase.result && phase.result.withConnectors)) sourceChosen.current = new Set(chosen);
    setPhase({ kind: 'setup' });
    requestAnimationFrame(() => setupFocusRef.current?.focus());
  };

  /** After a colour split with pins: straight on to the connectors of its parts. */
  const openConnectors = () => {
    setPhase({ kind: 'setup' });
    setTool('connectors');
    setVisited(previous => previous.has('connectors') ? previous : new Set([...previous, 'connectors']));
  };

  /** A tile: from a result or an error it goes back to the settings of that tool. */
  const selectTool = (next: Tool) => {
    if (phase.kind === 'result') backToSettings();
    else if (phase.kind === 'failed') setPhase({ kind: 'setup' });
    setTool(next);
    setVisited(previous => previous.has(next) ? previous : new Set([...previous, next]));
  };

  /** Saving always asks first: name, folder and (catalog) bundle, in the "save as new file" dialog. */
  const save = (target: 'catalog' | 'export'): Promise<boolean> => {
    if (phase.kind !== 'result' || !chosen.size || saveDialog) return Promise.resolve(false);
    setSaveError(null);
    // A plane cut saved without connectors asks once whether they should go on first.
    const askConnectors = connectorsWorth && !connectorHintShown.current.has(phase.result.sessionId);
    if (askConnectors) connectorHintShown.current.add(phase.result.sessionId);
    return new Promise<boolean>(done => setSaveDialog({ target, done, askConnectors }));
  };
  const closeSaveDialog = (savedNow: boolean) => {
    saveDialog?.done(savedNow);
    setSaveDialog(null);
  };
  const confirmSave = (choice: SaveChoice) => {
    if (phase.kind !== 'result' || !saveDialog) return;
    const target = saveDialog.target;
    const indices = [...chosen].sort((a, b) => a - b);
    const labels = saveLabels(phase.result, indices);
    setSaving(target);
    setSaveError(null);
    if (target === 'catalog') setLink(choice.linkOriginal);
    const job = target === 'catalog'
      ? saveSplitToCatalog(phase.result.sessionId, indices, '3mf', { name: choice.name, folder: choice.folder, linkOriginal: choice.linkOriginal, bundleName: choice.bundleName, ...(labels ? { labels } : {}) })
      : exportSplitParts(phase.result.sessionId, indices, format, { name: choice.name, folder: choice.folder, ...(labels ? { labels } : {}) });
    void job.then(done => {
      if (!done) { closeSaveDialog(false); return; }
      setSaved(done);
      if (target === 'catalog') onSaved?.(done);
      closeSaveDialog(true);
    }, error => { setSaveError(toAppError(error)); }).finally(() => setSaving(null));
  };
  const modelStem = displayName(modelName).replace(/\.[^.]+$/, '');
  // One adjusted file (fit, repair) is "-angepasst", a set of parts "-geteilt".
  const resultFiles = phase.kind === 'result' ? ('files' in phase.result ? phase.result.files.length : phase.result.parts.length) : 0;
  const defaultSaveName = `${modelStem}-${t(phase.kind === 'result' && 'files' in phase.result && resultFiles === 1 ? (tool === 'paint' ? 'splitSuffixPainted' : 'splitSuffixAdjusted') : 'splitSuffixSplit')}`;
  const saveRef = useRef(save);
  saveRef.current = save;
  const unsaved = phase.kind === 'result' && !saved;
  useEffect(() => { onGuardChange?.({ running, unsaved }); }, [onGuardChange, running, unsaved]);
  useEffect(() => {
    if (!controlRef) return;
    controlRef.current = { save: () => saveRef.current('catalog'), cancelRun: cancelRunning };
    return () => { controlRef.current = null; };
  }, [controlRef, cancelRunning]);

  const size = viewBox ? sizeOf(viewBox).map(v => Math.round(v)).join(' × ') : null;
  const progress = phase.kind === 'running' ? phase.progress : null;
  const percent = progress?.total ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : null;

  /** From a result back to the settings: an unsaved result asks first (Esc, button and tool tiles). */
  const leaveResult = (go: () => void) => { if (unsaved && onLeaveRequest) onLeaveRequest(go); else go(); };
  const backFromResult = () => leaveResult(backToSettings);
  const pickTile = (next: Tool) => leaveResult(() => selectTool(next));
  const toPlane = () => { selectTool('plane'); requestAnimationFrame(() => setupFocusRef.current?.focus()); };
  const toConnectors = () => { backToSettings(); selectTool('connectors'); };
  const showCheck = () => { selectTool('check'); setCheckSignal(n => n + 1); };

  // The main action and the way back are the same place for every tool; Enter and Esc trigger them.
  const resultPhase = phase.kind === 'result' && !running;
  const canAddConnectors = phase.kind === 'result' && !connectorsLocked && !('files' in phase.result && phase.result.withConnectors) && hasConnectorFaces(phase.result);
  // Catalog parts only once: after saving, the button says so until there is a new result.
  const savedToCatalog = !!saved?.fileIds.length;
  // Connectors make sense on a plane cut into two or more parts that share cut faces, with an engine that sets them.
  const connectorsWorth = phase.kind === 'result' && canAddConnectors && 'parts' in phase.result && chosen.size >= 2
    && engine.status === 'ready' && engine.info.commands.includes('add_connectors');
  const planeReady = canCut && !!settings && geometry.status === 'ready';
  const primary: { label: Key; disabled: boolean; run: () => void } = resultPhase
    ? { label: savedToCatalog ? 'splitSavedToCatalogButton' : 'splitSaveToCatalog', disabled: !chosen.size || !!saving || savedToCatalog, run: () => void save('catalog') }
    : tool === 'plane' ? { label: 'splitRun', disabled: running || !planeReady, run: startCut }
      : { label: tool === 'connectors' ? 'splitSetConnectors' : tool === 'check' ? 'splitCheckModel' : tool === 'paint' ? 'splitPaintApply' : 'splitRun', disabled: running || !!toolDisabled[tool] || toolsBlocked, run: () => toolActions.current[tool]?.() };
  const cancel: { label: Key; run: () => void } | null = running ? { label: 'splitCancelRun', run: cancelRunning }
    : resultPhase ? { label: 'splitBackToSettings', run: backFromResult } : null;
  const keyRef = useRef({ primary, cancel, saving });
  keyRef.current = { primary, cancel, saving };
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.altKey || event.ctrlKey || event.metaKey) return;
      const target = event.target as HTMLElement | null;
      if (target?.closest('[role="dialog"]')) return;
      const inside = !target || target === document.body || !!bodyRef.current?.contains(target);
      if (!inside) return;
      const { primary: main, cancel: way, saving: busySaving } = keyRef.current;
      if (event.key === 'Escape' && way && !busySaving) { event.preventDefault(); way.run(); }
      else if (event.key === 'Enter' && !main.disabled) {
        const tag = target?.tagName;
        const typing = tag === 'INPUT' && ['text', 'number', 'search'].includes((target as HTMLInputElement).type);
        if (typing || target === document.body) { event.preventDefault(); main.run(); }
      }
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, []);

  // The failure notice sits at the top of the side panel; with the panel scrolled down to the cut face fields it would stay out of sight.
  const failed = phase.kind === 'failed';
  useEffect(() => { if (failed) failedRef.current?.scrollIntoView?.({ block: 'nearest' }); }, [failed]);

  // Tiles that cannot be used now say why.
  const locked: Partial<Record<Tool, Key>> = {};
  if (toolsBlocked) for (const task of TASKS) locked[task.id] = 'splitToolUnavailable';
  else {
    if (engine.status === 'ready' && !canCut) locked.plane = 'splitNoCutCommand';
    if (engine.status === 'ready' && !canPaint) locked.paint = 'splitPaintNeedsEngine';
    else if (!paintable) locked.paint = 'splitPaintNeeds3mf';
    if (connectorsLocked) locked.connectors = lastResult ? 'splitTaskConnectorsAfterFit' : 'splitTaskConnectorsLocked';
  }
  const activeTool = phase.kind === 'result' ? null : tool;

  // The A/B switch belongs to a plane: while placing it and on the parts it made.
  const sidesShown = phase.kind === 'result'
    ? 'parts' in phase.result && sourcePlanes.current.length > 0
    : tool === 'plane' && !plannedView;
  const onOnly = sidesShown ? (side: Side) => {
    if (phase.kind !== 'result') setPlaneEdited(true);
    setOnly(side);
  } : undefined;

  // A model that cannot be loaded says what happened, why and what to do, instead of loading on.
  const loadFailure = geometry.status === 'failed' ? geometry.error : null;
  const tooLarge = loadFailure?.message === 'previewTooLarge';
  const failureText = !loadFailure ? null
    : tooLarge ? t('splitModelTooLargeText').replace('{0}', num(MAX_SOURCE_TRIANGLES))
      : loadFailure.message === 'splitLoadTimeout' ? t('splitLoadTimeout').replace('{0}', num(LOAD_TIMEOUT_MS / 60_000)) : null;
  const loadingText = t(slowLoad ? 'splitLoadingLarge' : 'splitLoadingModel');
  // Why the main button cannot be used, as its tooltip.
  const primaryReason: Key | null = !primary.disabled || running || resultPhase || tool !== 'plane' ? null
    : geometry.status === 'failed' ? 'splitRunModelFailed'
      : geometry.status === 'loading' ? 'splitRunWaitModel'
        : engine.status === 'loading' ? 'splitterStarting'
          : engine.status === 'failed' ? 'splitterAreaUnavailableTitle'
            : !canCut ? 'splitNoCutCommand' : null;

  const hint: Key = phase.kind === 'running' ? 'splitHintRunning' : phase.kind === 'result' ? 'splitHintResult' : HINTS[tool];
  const undoState = history.current;
  const showUndo = phase.kind !== 'result' && tool === 'plane' && !!settings;

  const figureView = figureRowsList.length && phase.kind !== 'result' ? {
    ofMesh, chosen: figureChoice, hovered: figureHover, onHover: setFigureHover,
    onPick: running ? undefined : (objectId: number, add: boolean) => chooseFigures(pickFigure(figureRowsList, figureChoice, objectId, add)),
  } : undefined;
  const preview = phase.kind === 'result'
    ? <SplitResultPreview result={phase.result} planes={sourcePlanes.current} spread={resultSpread} highlighted={highlighted} only={sidesShown ? only : null} onOnly={onOnly} painted={tool === 'paint'} captureRef={previewCapture} />
    : tool === 'paint' && paintStore && geometry.status === 'ready'
      ? <PaintPreview store={paintStore} viewBox={geometry.box} active={!running && !saving} captureRef={previewCapture} />
    : plannedView && geometry.status === 'ready'
      ? <SplitPreview printerId={fitPrinterId ?? whereTarget?.id} captureRef={previewCapture} meshes={geometry.meshes} box={onBed && plannedView.bedBox ? plannedView.bedBox : box ?? geometry.box} viewBox={onBed && plannedView.bedBox ? undefined : geometry.box} figures={figureView}
          planes={onBed && plannedView.bedBox ? [] : plannedView.planes} selected={-1} spread={0} showCaps fitParts={plannedView.parts} markers={plannedMarkers ?? undefined}
          fitBed={plannedView.bedBox ? { on: onBed, onChange: setFitOnBed, plates: plannedView.plates, plateStride: plannedView.plateStride, outline: tool === 'fit' ? fitPreview?.bed : undefined } : undefined} />
      // Connectors go onto the parts of the last result, so the preview shows those parts with the planned positions.
      : tool === 'connectors' && lastResult && !connectorsLocked ? <SplitResultPreview result={lastResult} planes={sourcePlanes.current} spread={0} highlighted={null} markers={connectorMarkers ?? undefined} captureRef={previewCapture} />
        : geometry.status === 'ready' && settings && box
          ? <SplitPreview printerId={fitPrinterId ?? whereTarget?.id} captureRef={previewCapture} meshes={geometry.meshes} box={box} viewBox={geometry.box} figures={figureView} planes={aiPlanes.length ? aiPlanes : tool === 'plane' ? (wherePlanes ?? cutPlanes) : []} selected={aiPlanes.length || wherePlanes ? -1 : selectedIndex} spread={tool === 'plane' ? settings.spread : 0} showCaps={settings.cap}
            only={sidesShown ? only : null} onOnly={onOnly}
            paint={tool === 'color' ? { palette: geometry.palette, selected: colorSelection === 'all' ? null : Number(colorSelection), hovered: colorHover,
              onPick: filament => setColorSelection(current => current === String(filament) ? 'all' : String(filament)) } : undefined} />
          : loadFailure
            ? <div className="p-4 pt-24"><div role="alert" className="max-w-[520px] space-y-1 rounded-[4px] border border-[var(--crit)] bg-[var(--panel)] p-3">
              <p className="m-0 text-small font-semibold">{t(tooLarge ? 'splitModelTooLargeTitle' : 'splitLoadFailedTitle')}</p>
              <p className="m-0 text-small text-[var(--ink-2)] break-words">{failureText ?? <ErrorText error={loadFailure} />}</p>
            </div></div>
            : <p role="status" className="m-0 p-4 pt-24 text-small text-[var(--ink-2)]">{loadingText}</p>;

  return (
    <div ref={bodyRef} className="flex-1 min-h-0 flex flex-col overflow-y-auto min-[900px]:flex-row min-[900px]:overflow-hidden">
      <section aria-label={t('splitPreviewLabel')} className="relative flex-none h-[56vh] min-h-[320px] min-w-0 min-[900px]:flex-1 min-[900px]:h-auto min-[900px]:min-h-0 bg-[var(--plate,var(--panel-2))]">
        <div className="absolute inset-0">{preview}</div>

        <div className="absolute left-3 top-3 z-10 flex flex-col items-start gap-2 max-w-[min(360px,calc(100%-24px))] pointer-events-none">
          {showUndo && <div className="flex gap-1 pointer-events-auto">
            <button type="button" className={iconButton} aria-label={t('splitUndo')} title={t('splitUndo')} disabled={running || !undoState.past.length} onClick={undo}><UndoIcon /></button>
            <button type="button" className={iconButton} aria-label={t('splitRedo')} title={t('splitRedo')} disabled={running || !undoState.future.length} onClick={redo}><UndoIcon flip /></button>
          </div>}
          {resultPhase && <button type="button" className={`${overlayButton} pointer-events-auto inline-flex items-center gap-1.5`} disabled={!!saving} onClick={backFromResult}>
            <UndoIcon />{t('splitBackToSettings')}</button>}
          {!loadFailure && <p className="m-0 px-3 py-2 rounded-[4px] border border-[var(--line)] bg-[var(--panel)] text-small text-[var(--ink-2)] shadow-sm">{t(hint)}</p>}
          {geometry.status === 'ready' && geometry.simplified && phase.kind !== 'result' && <p role="note" className="m-0 px-3 py-2 rounded-[4px] border border-[var(--line)] bg-[var(--panel)] text-caption text-[var(--ink-2)] shadow-sm">
            {t('splitPreviewSimplified').replace('{0}', num(geometry.triangles)).replace('{1}', num(geometry.sourceTriangles))}</p>}
        </div>

        {resultPhase && <div role="group" aria-label={t('splitResultActions')} className="absolute right-3 top-3 z-10 flex flex-wrap items-center justify-end gap-2 max-w-[calc(100%-24px)]">
          <fieldset title={t('splitFormat')} className="m-0 px-1 h-8 border border-[var(--line-strong)] rounded-[3px] bg-[var(--panel)] shadow-sm flex items-center gap-1 text-small">
            <legend className="sr-only">{t('splitFormat')}</legend>
            {(['3mf', 'stl'] as PartFormat[]).map(f => (
              <label key={f} className={`relative h-6 px-2 rounded-[2px] flex items-center gap-1 cursor-pointer font-semibold ${format === f ? 'bg-[var(--accent-soft)] text-[var(--ink)]' : 'text-[var(--ink-2)]'}`} title={t(f === '3mf' ? 'splitFormat3mfHint' : 'splitFormatStlHint')}>
                <input type="radio" className="sr-only" name={`${id}-format`} checked={format === f} onChange={() => setFormat(f)} />
                {f.toUpperCase()}
              </label>
            ))}
          </fieldset>
          <button type="button" className={overlayButton} disabled={!chosen.size || !!saving} onClick={() => void save('export')}>{t('splitExport')}</button>
        </div>}
      </section>

      <aside aria-label={t('splitSidebarLabel')} className="flex-none flex flex-col min-[900px]:w-[360px] min-[900px]:min-h-0 border-t min-[900px]:border-t-0 min-[900px]:border-l border-[var(--line)] bg-[var(--panel)]">
        <div className="relative p-3 space-y-4 min-[900px]:flex-1 min-[900px]:min-h-0 min-[900px]:overflow-y-auto">
          <section aria-label={t('splitModelChip')} className="space-y-1">
          <div className="rounded-[4px] border border-[var(--line)] bg-[var(--panel-2)] p-2 flex items-center gap-3">
            <div className="w-12 h-12 shrink-0 rounded-[3px] overflow-hidden border border-[var(--line)] bg-[var(--panel)] flex items-center justify-center text-[var(--ink-3)]">
              {modelImage ? <img src={modelImage} alt="" className="w-full h-full object-cover" /> : <Icon name="model" size={24} />}
            </div>
            <div className="min-w-0 flex-1">
              <p className="m-0 text-small font-semibold text-[var(--ink)] truncate" title={displayName(modelName)}>{displayName(modelName)}</p>
              <p className="m-0 text-caption text-[var(--ink-2)] tabular-nums">
                {size ? `${size} mm` : loadFailure ? t('splitLoadFailedTitle') : loadingText}
                {geometry.status === 'ready' && <> · {t('splitTriangles').replace('{0}', num(geometry.sourceTriangles))}</>}
              </p>
            </div>
          </div>
          <div className="flex items-center justify-between gap-2 text-caption">
            <span className="text-[var(--ink-2)]">{t('splitOriginalUnchanged')}</span>
            {onChangeModel && <button type="button" className="min-h-7 px-1 border-0 bg-transparent text-small font-semibold text-[var(--accent)] underline-offset-2 hover:underline cursor-pointer disabled:opacity-50 disabled:cursor-default focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
              disabled={running || !!saving} onClick={onChangeModel}>{t('splitModelChange')}</button>}
          </div>
          </section>

          {geometry.status === 'ready' && <MemoryWarning triangles={geometry.sourceTriangles} />}
          <VolumesNotice figures={figures} />

          {figureRowsList.length > 0 && <FigurePicker rows={figureRowsList} chosen={figureChoice} onChosen={chooseFigures} hovered={figureHover} onHover={setFigureHover}
            disabled={running || !!saving || phase.kind === 'result'} />}

          {phase.kind !== 'result' && printers && canDescribe && <WoTeilen fileId={fileId} printer={whereTarget} scope={scope} disabled={running || !!saving || !settings}
            onPreview={showSuggestion} onApply={takeOverPlanes} currentPlaneIds={settings?.planes.map(p => p.id)} />}

          <div hidden={phase.kind === 'result'}>
            <AiProposalsPanel fileId={fileId} disabled={running || !!saving} onBusy={setOperationBusy} onRun={onAiRun} onResult={acceptResult} onPlanes={setAiPlanes} />
          </div>

          <SplitToolTiles selected={activeTool} onPick={pickTile} locked={locked} busy={running} />

          {engine.status === 'loading' && <p role="status" className="m-0 text-small">{t('splitterStarting')}</p>}
          {toolsBlocked && <div role="alert" className="space-y-2 rounded-[4px] border border-[var(--crit)] p-3">
            <p className="m-0 text-small font-semibold">{t('splitterAreaUnavailableTitle')}</p>
            <p className="m-0 text-small text-[var(--ink-2)]">{t('splitterAreaUnavailableText')}</p>
            <button type="button" className={catalogActionButton} onClick={retry}>{t('splitterRetry')}</button>
          </div>}
          {geometry.status === 'failed' && !toolsBlocked && !tooLarge && <button type="button" className={catalogActionButton} onClick={retry}>{t('splitterRetry')}</button>}

          {phase.kind === 'running' && (
            <div role="status" aria-live="polite" className="space-y-2">
              <p className="m-0 text-small font-semibold">{t('splitRunning')}</p>
              <p className="m-0 text-small">{t(STAGES[progress?.stage ?? 'prepare'] ?? 'splitStageCut')}{percent !== null && <span className="tabular-nums"> · {percent} %</span>}</p>
              <progress className="w-full accent-[var(--accent)]" max={100} value={percent ?? undefined} aria-label={t('splitProgressLabel')} />
            </div>
          )}
          {phase.kind === 'failed' && (
            <div ref={failedRef} role="alert" className="space-y-2 rounded-[4px] border border-[var(--crit)] p-3">
              <p className="m-0 text-small font-semibold">{t('splitFailedTitle')}</p>
              <p className="m-0 text-small text-[var(--crit)] break-words"><CutErrorText error={phase.error} /></p>
              <button type="button" className={catalogActionButton} onClick={showCheck} disabled={running}>{t('splitCheckModel')}</button>
            </div>
          )}

          {phase.kind === 'result' && <div className="space-y-4 pt-3 border-t border-[var(--line)]">
            {!('files' in phase.result) && !!phase.result.skippedSections && (
              <p role="status" className="status-warn m-0 rounded-[6px] border px-3 py-2 text-small">{skippedText(t, phase.result.skippedSections)}</p>
            )}
            <SplitResultPanel bounded={sourcePlanes.current.length > 0 && sourcePlanes.current.every(p => p.region)} onHighlight={setHighlighted} headingRef={resultHeadingRef} result={phase.result} chosen={chosen} onChosen={setChosen}
              saving={saving} saved={saved} error={saveError && !saveDialog ? <SplitErrorText error={saveError} /> : null} onShowInCatalog={onShowInCatalog} onOpenInSlicer={onOpenInSlicer} />
            <label className="block text-small">{t('splitSpread')} · <span className="tabular-nums">{resultSpread} mm</span>
              <input type="range" min={0} max={box ? Math.max(...sizeOf(box)) : 100} step={0.1} value={resultSpread} onChange={e => setResultSpread(Number(e.target.value))} className="block w-full accent-[var(--accent)]" />
            </label>
            <div className="flex flex-wrap gap-2">
              {canAddConnectors && !running && <button type="button" className={catalogActionButton} disabled={!!saving} onClick={toConnectors}>{t('splitResultAddConnectors')}</button>}
              {'files' in phase.result && phase.result.withConnectors && lastResult && <button type="button" className={catalogActionButton} disabled={!!saving} onClick={() => {
                setPhase({ kind: 'result', result: lastResult }); setChosen(new Set(sourceChosen.current)); setHighlighted(null); setSaved(null); setSaveError(null);
                requestAnimationFrame(() => resultHeadingRef.current?.focus());
              }}>{t('splitBackToCut')}</button>}
            </div>
            {/* A painting just applied can go straight on into printable colour parts. */}
            {tool === 'paint' && 'files' in phase.result && phase.result.files.length === 1 && !phase.result.partDetails && canColorLayer && <section className="space-y-2 pt-3 border-t border-[var(--line)]" aria-label={t('splitColorsAfterPaint')}>
              <h3 className="m-0 text-body font-semibold">{t('splitColorsAfterPaint')}</h3>
              <fieldset disabled={running || !!saving} className="m-0 p-0 border-0 min-w-0">
                <ColorSplitPanel key={phase.result.sessionId} fileId={fileId} input={`session:${phase.result.sessionId}/${phase.result.files[0]}`} onResult={acceptResult} onBusy={setOperationBusy}
                  palette={geometry.status === 'ready' ? geometry.palette : []} canInterlock={canInterlock} canParts={canColorParts} canLayer canLayerClearance={canLayerClearance} canLayerPegs={canLayerPegs} canLayerRebate={canLayerRebate} canLayerRibs={canLayerRibs} printProfile={printProfile} />
              </fieldset>
            </section>}
            {'files' in phase.result && !phase.result.withConnectors && <PartCheckPanel key={phase.result.sessionId} fileId={fileId} sessionId={phase.result.sessionId} files={phase.result.files}
              onResult={acceptResult} onBusy={setOperationBusy} disabled={running || !!saving} />}
          </div>}

          <div hidden={phase.kind === 'result'} className="space-y-3 pt-3 border-t border-[var(--line)]">
            <h3 className="m-0 text-body font-semibold">{t(TASKS.find(x => x.id === tool)!.label)}</h3>
            <FigureScopeContext.Provider value={scope}>
            <ToolActionContext.Provider value={registry}>
              {/* The check stays mounted: a failed cut asks it to run from elsewhere. */}
              <div hidden={tool !== 'check'}>
                <MeshCheckPanel key={scopeKey} fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} disabled={running || !!saving || toolsBlocked} runSignal={checkSignal} />
              </div>
              {TASKS.filter(x => x.id !== 'check' && visited.has(x.id)).map(x => <div key={x.id} hidden={tool !== x.id}>
                <fieldset disabled={running || toolsBlocked || phase.kind === 'result'} className="m-0 p-0 border-0 min-w-0">
                {x.id === 'plane' && (box && settings
                  ? <PlaneCutPanel box={box} settings={settings} onChange={changeSettings} canRegion={canRegion} />
                  : loadFailure ? <p className="m-0 text-small text-[var(--ink-2)]">{t('splitRunModelFailed')}</p>
                    : <p role="status" className="m-0 text-small text-[var(--ink-2)]">{loadingText}</p>)}
                {x.id === 'color' && <ColorSplitPanel key={scopeKey} fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} palette={geometry.status === 'ready' ? geometry.palette : []} selection={colorSelection} onSelection={setColorSelection} canInterlock={canInterlock} canParts={canColorParts} canLayer={canColorLayer} canLayerClearance={canLayerClearance} canLayerPegs={canLayerPegs} canLayerRebate={canLayerRebate} canLayerRibs={canLayerRibs} printProfile={printProfile} onConnectors={openConnectors} onHover={setColorHover} />}
                {x.id === 'paint' && paintStore && geometry.status === 'ready' && <PaintPanel fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} store={paintStore}
                  active={tool === 'paint' && phase.kind !== 'result' && !running} simplified={geometry.simplified} sourceTriangles={geometry.sourceTriangles} />}
                {x.id === 'fit' && <FitPanel key={scopeKey} fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} onPreview={setFitPreview} onPrinter={setFitPrinterId} />}
                {x.id === 'connectors' && <ConnectorsPanel fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} source={lastResult} onPlane={toPlane}
                  active={tool === 'connectors' && phase.kind !== 'result' && phase.kind !== 'running'} onMarkers={setConnectorMarkers} canTilt={canTilt} />}
                </fieldset>
              </div>)}
            </ToolActionContext.Provider>
            </FigureScopeContext.Provider>
          </div>
        </div>

        <div className="sticky bottom-0 min-[900px]:static flex-none p-3 border-t border-[var(--line)] bg-[var(--panel)] flex items-center gap-2">
          {cancel && !resultPhase && <button type="button" className={`${catalogActionButton} flex-1 h-10 leading-tight`} disabled={!!saving} onClick={cancel.run}>{t(cancel.label)}</button>}
          <button ref={setupFocusRef} type="button" data-primary className={`${primaryButton} flex-1 h-10 leading-tight`} disabled={primary.disabled}
            title={primaryReason ? t(primaryReason) : undefined} onClick={primary.run}>{resultPhase && <Icon name="save-parts" size={18} mono className="mr-1.5" />}{t(primary.label)}</button>
        </div>
      </aside>
      {saveDialog && phase.kind === 'result' && <SplitSaveDialog target={saveDialog.target} sessionId={phase.result.sessionId} indices={[...chosen].sort((a, b) => a - b)} format={saveDialog.target === 'catalog' ? '3mf' : format}
        defaultName={defaultSaveName} defaultBundleName={modelStem} defaultLink={link} busy={!!saving}
        error={saveError ? <SplitErrorText error={saveError} /> : null} onCancel={() => { setSaveError(null); closeSaveDialog(false); }} onConfirm={confirmSave}
        onSetConnectors={saveDialog.askConnectors ? () => { setSaveError(null); closeSaveDialog(false); toConnectors(); } : undefined}
        labels={saveLabels(phase.result, [...chosen].sort((a, b) => a - b))} />}
    </div>
  );
}
