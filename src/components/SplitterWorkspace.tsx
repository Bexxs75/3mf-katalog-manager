import { useCallback, useEffect, useId, useMemo, useRef, useState, type MutableRefObject, type ReactNode } from 'react';
import { useT } from '../i18n/LanguageContext';
import type { Translations } from '../i18n/types';
import { displayName } from '../lib/displayName';
import { toAppError, type AppError } from '../lib/errors';
import { invoke } from '../lib/transport';
import { decodeModelGeometry, type GeometryColor, type ParsedMesh } from '../lib/parseModelGeometry';
import { getSplitterEngineInfo, type EngineInfo } from '../lib/api/addons';
import {
  cancelSplit, cutPlane, discardSplit, exportSplitParts, saveSplitToCatalog,
  type PartFormat, type SavedParts, type SplitProgress, type SplitOutput,
} from '../lib/api/splitter';
import type { SplitterControl, SplitterGuardState } from '../lib/splitterGuard';
import { boundsOf, cutPlaneOf, defaultPlane, sizeOf, type CutPlane, type Box } from '../lib/splitPlanes';
import { ErrorText } from '../diagnostics/ErrorText';
import { catalogActionBase, catalogActionButton } from './CatalogActionDialog';
import { SplitResultPreview } from './splitter/SplitResultPreview';
import { SplitPreview } from './splitter/SplitPreview';
import { PlaneCutPanel, type PlaneCutSettings } from './splitter/PlaneCutPanel';
import { ColorSplitPanel } from './splitter/ColorSplitPanel';
import { FitPanel, type FitPreview } from './splitter/FitPanel';
import { fitPlanView } from '../lib/fitPlanView';
import { ConnectorsPanel } from './splitter/ConnectorsPanel';
import type { ConnectorMarker } from '../lib/connectorPlan';
import { MeshCheckPanel } from './splitter/MeshCheckPanel';
import { PartCheckPanel } from './splitter/PartCheckPanel';
import { useNumberFormat } from './splitter/useFormat';
import { SplitErrorText } from './splitter/useSplitOperation';
import { SplitResultPanel, initialSelection } from './splitter/SplitResultPanel';
import { SplitTaskTiles, TASKS } from './splitter/SplitTaskTiles';
import { ToolActionContext, type Tool, type ToolActionRegistry } from './splitter/ToolAction';

type Key = { [K in keyof Translations]: Translations[K] extends string ? K : never }[keyof Translations];

type Engine = { status: 'loading' } | { status: 'ready'; info: EngineInfo } | { status: 'failed'; error: AppError };
type Geometry = { status: 'loading' } | { status: 'ready'; meshes: ParsedMesh[]; palette: GeometryColor[]; box: Box; triangles: number } | { status: 'failed'; error: AppError };
type Phase =
  | { kind: 'setup' }
  | { kind: 'running'; progress: SplitProgress | null }
  | { kind: 'failed'; error: AppError }
  | { kind: 'result'; result: SplitOutput };

const primaryButton = `${catalogActionBase} border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink,white)]`;

const STAGES: Record<string, Key> = { prepare: 'splitStagePrepare', read: 'splitStageRead', cut: 'splitStageCut', write: 'splitStageWrite' };

export interface SplitterShellParts {
  /** Preview, status line and tools/result. */
  body: ReactNode;
  /** Action row (run, save, export, close). */
  footer: ReactNode;
  /** A cut or a save is running: the shell must not close. */
  busy: boolean;
}

interface Props {
  fileId: string;
  /** File name of the model the splitter was opened for. */
  modelName: string;
  /** Without it there is no close button (the area in the left rail has none). */
  onClose?: () => void;
  /** New catalog models were made from the parts. */
  onSaved?: (saved: SavedParts) => void;
  /** Wraps body and footer: the dialog puts them in its window, the area puts them on the page. */
  shell: (parts: SplitterShellParts) => ReactNode;
  /** Area only: when the engine does not start, the tools are greyed out and a message with a retry is shown. */
  areaMode?: boolean;
  /** The area reads this to save or cancel before it switches model or leaves. */
  controlRef?: MutableRefObject<SplitterControl | null>;
  /** Tells the area what would be lost on leaving (running calculation, unsaved result). */
  onGuardChange?: (state: SplitterGuardState) => void;
  /** After saving to the catalog: show the new models there. */
  onShowInCatalog?: (fileIds: string[]) => void;
}

/**
 * The content of the splitter: a 3D preview with the cut planes on the left, the
 * tools as tabs on the right. After a cut the result (parts list, saving,
 * export) takes the place of the tabs. Previous sessions remain available for connectors
 * until the component unmounts. Used by the dialog and by the splitter area.
 */
export function SplitterWorkspace({ fileId, modelName, onClose, onSaved, shell, areaMode, controlRef, onGuardChange, onShowInCatalog }: Props) {
  const t = useT();
  const num = useNumberFormat();
  const id = useId();
  const [engine, setEngine] = useState<Engine>({ status: 'loading' });
  const [geometry, setGeometry] = useState<Geometry>({ status: 'loading' });
  const [attempt, setAttempt] = useState(0);
  const [tool, setTool] = useState<Tool | null>(null);
  const [visited, setVisited] = useState<Set<Tool>>(new Set());
  const selectTool = (next: Tool | null) => { setTool(next); if (next) setVisited(previous => new Set([...previous, next])); };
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
  const [resultSpread, setResultSpread] = useState(0);
  const sourceChosen = useRef<Set<number>>(new Set());
  const sourcePlanes = useRef<CutPlane[]>([]);
  const [settings, setSettings] = useState<PlaneCutSettings | null>(null);
  const [phase, setPhase] = useState<Phase>({ kind: 'setup' });
  const [operationBusy, setOperationBusy] = useState(false);
  const [lastResult, setLastResult] = useState<SplitOutput | null>(null);
  const [chosen, setChosen] = useState<Set<number>>(new Set());
  const [name, setName] = useState('');
  const [link, setLink] = useState(true);
  const [format, setFormat] = useState<PartFormat>('3mf');
  const [saving, setSaving] = useState<'catalog' | 'export' | null>(null);
  const [saveError, setSaveError] = useState<AppError | null>(null);
  const [saved, setSaved] = useState<SavedParts | null>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const footerRef = useRef<HTMLDivElement>(null);
  const runningRef = useRef(false);
  const resultHeadingRef = useRef<HTMLHeadingElement>(null);
  const setupFocusRef = useRef<HTMLButtonElement>(null);
  const sessionsRef = useRef(new Set<string>());
  const mountedRef = useRef(true);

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
    invoke<ArrayBuffer>('get_model_geometry', { fileId }).then(buffer => {
      if (!current) return;
      const { meshes, palette } = decodeModelGeometry(buffer);
      const box = boundsOf(meshes.map(m => m.position));
      if (!box) { setGeometry({ status: 'failed', error: { message: 'stlNothingToExport', unexpected: false } }); return; }
      const triangles = meshes.reduce((n, m) => n + m.index.length / 3, 0);
      setGeometry({ status: 'ready', meshes, palette, box, triangles });
      setSettings(previous => {
        if (previous) return previous;
        const plane = defaultPlane(box);
        return { planes: [plane], selectedId: plane.id, cap: true, keep: 'both', spread: 0 };
      });
    }, error => { if (current) setGeometry({ status: 'failed', error: toAppError(error) }); });
    return () => { current = false; };
  }, [fileId, attempt]);

  // A session nobody saved is deleted when the window closes.
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (runningRef.current) void cancelSplit().catch(() => {});
      for (const session of sessionsRef.current) void discardSplit(session).catch(() => {});
    };
  }, []);

  const box = geometry.status === 'ready' ? geometry.box : null;
  const cutPlanes = useMemo(() => (settings && box ? settings.planes.map(p => cutPlaneOf(p, box)) : []), [settings, box]);
  const selectedIndex = settings ? Math.max(0, settings.planes.findIndex(p => p.id === settings.selectedId)) : 0;
  const canCut = engine.status === 'ready' && engine.info.commands.includes('cut_plane');
  const running = phase.kind === 'running' || operationBusy;
  runningRef.current = running;
  // Parts on the bed after fitting can take connectors when the fit plan and printer came along.
  const fitSource = lastResult && 'files' in lastResult ? lastResult.fit : undefined;
  const connectorsLocked = !lastResult || ('files' in lastResult && !!lastResult.placedOnBed && !fitSource);
  // A fit plan is shown on the model itself: every part in its colour, the connectors on its faces.
  const planned = tool === 'fit' ? fitPreview?.result : tool === 'connectors' ? fitSource?.result : undefined;
  const plannedView = useMemo(() => (planned ? fitPlanView(planned) : null), [planned]);
  const plannedMarkers = tool === 'fit' ? fitPreview?.markers : connectorMarkers;

  const toolsBlocked = !!areaMode && engine.status === 'failed';
  const retry = useCallback(() => { (closeRef.current ?? setupFocusRef.current)?.focus(); setAttempt(n => n + 1); }, []);

  const startCut = () => {
    if (!settings || !canCut) return;
    setSaved(null);
    setSaveError(null);
    setPhase({ kind: 'running', progress: null });
    cutPlane(fileId, cutPlanes, settings.cap, progress => setPhase(p => (p.kind === 'running' ? { kind: 'running', progress } : p))).then(result => {
      if (!mountedRef.current) { void discardSplit(result.sessionId).catch(() => {}); return; }
      sessionsRef.current.add(result.sessionId);
      setLastResult(result);
      sourcePlanes.current = cutPlanes;
      sourceChosen.current = initialSelection(result.parts, settings.keep);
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

  const save = (target: 'catalog' | 'export'): Promise<boolean> => {
    if (phase.kind !== 'result' || !chosen.size) return Promise.resolve(false);
    const indices = [...chosen].sort((a, b) => a - b);
    setSaving(target);
    setSaveError(null);
    const job = target === 'catalog'
      ? saveSplitToCatalog(phase.result.sessionId, indices, format, link, name.trim())
      : exportSplitParts(phase.result.sessionId, indices, format, name.trim());
    return job.then(done => {
      if (!done) return false;
      setSaved(done);
      if (target === 'catalog') onSaved?.(done);
      return true;
    }, error => { setSaveError(toAppError(error)); return false; }).finally(() => setSaving(null));
  };
  const saveRef = useRef(save);
  saveRef.current = save;
  const unsaved = phase.kind === 'result' && !saved;
  useEffect(() => { onGuardChange?.({ running, unsaved }); }, [onGuardChange, running, unsaved]);
  useEffect(() => {
    if (!controlRef) return;
    controlRef.current = { save: () => saveRef.current('catalog'), cancelRun: () => { void cancelSplit().catch(() => {}); } };
    return () => { controlRef.current = null; };
  }, [controlRef]);

  const size = box ? sizeOf(box).map(v => Math.round(v)).join(' × ') : null;
  const progress = phase.kind === 'running' ? phase.progress : null;
  const percent = progress?.total ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : null;

  const toPlane = () => { selectTool('plane'); requestAnimationFrame(() => setupFocusRef.current?.focus()); };
  const toConnectors = () => { backToSettings(); selectTool('connectors'); };
  const showCheck = () => setCheckSignal(n => n + 1);

  // The main action and the way out are the same place for every task; Enter and Esc trigger them.
  const resultPhase = phase.kind === 'result' && !running;
  const canAddConnectors = phase.kind === 'result' && !connectorsLocked && !('files' in phase.result && phase.result.withConnectors);
  const planeReady = canCut && !!settings && geometry.status === 'ready';
  const primary: { label: Key; disabled: boolean; run: () => void } | null = resultPhase
    ? { label: 'splitSaveToCatalog', disabled: !chosen.size || !!saving, run: () => void save('catalog') }
    : tool === 'plane' ? { label: 'splitRun', disabled: running || !planeReady, run: startCut }
      : tool ? { label: tool === 'connectors' ? 'splitSetConnectors' : 'splitRun', disabled: running || !!toolDisabled[tool] || toolsBlocked, run: () => toolActions.current[tool]?.() }
        : null;
  const cancel: { label: Key; run: () => void } | null = running ? { label: 'splitCancelRun', run: () => void cancelSplit() }
    : resultPhase ? { label: 'splitBackToSettings', run: backToSettings }
      : tool ? { label: 'splitCancel', run: () => selectTool(null) } : null;
  const keyRef = useRef({ primary, cancel, saving });
  keyRef.current = { primary, cancel, saving };
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.altKey || event.ctrlKey || event.metaKey) return;
      const target = event.target as HTMLElement | null;
      if (target?.closest('[role="dialog"]')) return;
      const inside = !target || target === document.body || !!bodyRef.current?.contains(target) || !!footerRef.current?.contains(target);
      if (!inside) return;
      const { primary: main, cancel: way, saving: busySaving } = keyRef.current;
      if (event.key === 'Escape' && way && !busySaving) { event.preventDefault(); way.run(); }
      else if (event.key === 'Enter' && main && !main.disabled) {
        const tag = target?.tagName;
        const typing = tag === 'INPUT' && ['text', 'number', 'search'].includes((target as HTMLInputElement).type);
        if (typing || target === document.body) { event.preventDefault(); main.run(); }
      }
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, []);

  const footer = (
    <div ref={footerRef} className="flex flex-wrap items-center gap-2">
      {resultPhase && <>
        {'files' in phase.result && phase.result.withConnectors && lastResult && <button type="button" className={catalogActionButton} disabled={!!saving} onClick={() => {
          setPhase({ kind: 'result', result: lastResult }); setChosen(new Set(sourceChosen.current)); setHighlighted(null); setSaved(null); setSaveError(null);
          requestAnimationFrame(() => resultHeadingRef.current?.focus());
        }}>{t('splitBackToCut')}</button>}
        <fieldset className="m-0 p-0 border-0 flex items-center gap-3 text-small">
          <legend className="sr-only">{t('splitFormat')}</legend>
          {(['3mf', 'stl'] as PartFormat[]).map(f => (
            <label key={f} className="flex items-center gap-1" title={t(f === '3mf' ? 'splitFormat3mfHint' : 'splitFormatStlHint')}>
              <input type="radio" name={`${id}-format`} checked={format === f} onChange={() => setFormat(f)} />
              {f.toUpperCase()}
            </label>
          ))}
        </fieldset>
        <button type="button" className={catalogActionButton} disabled={!chosen.size || !!saving} onClick={() => void save('export')}>{t('splitExport')}</button>
      </>}
      {(engine.status === 'failed' || geometry.status === 'failed') && <button type="button" className={catalogActionButton} onClick={retry}>{t('splitterRetry')}</button>}
      <span className="flex-1" />
      {onClose && <button ref={closeRef} type="button" data-initial-focus className={catalogActionButton} onClick={onClose} disabled={running || !!saving}>{t('splitterClose')}</button>}
      {cancel && <button type="button" className={catalogActionButton} disabled={!!saving} onClick={cancel.run}>{t(cancel.label)}</button>}
      {primary && <button ref={setupFocusRef} type="button" className={primaryButton} disabled={primary.disabled} onClick={primary.run}>{t(primary.label)}</button>}
    </div>
  );

  const body = (
    <div ref={bodyRef} className="space-y-4">
      <MeshCheckPanel fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} disabled={running || !!saving} runSignal={checkSignal} />
      <p className="m-0 text-small text-[var(--ink-2)] break-words">
        {displayName(modelName)}
        {size && <> · <span className="tabular-nums">{size} mm</span></>}
        {geometry.status === 'ready' && <> · <span className="tabular-nums">{t('splitTriangles').replace('{0}', num(geometry.triangles))}</span></>}
        {' · '}{t('splitOriginalUnchanged')}
      </p>

      <div className="grid items-stretch gap-4 md:grid-cols-[minmax(0,1fr)_minmax(280px,400px)]">
        <div className="relative min-w-0 min-h-[300px] md:min-h-[460px] rounded-[3px] border border-[var(--line)] overflow-hidden">
          <div className="absolute inset-0">
          {phase.kind === 'result' ? <SplitResultPreview result={phase.result} planes={sourcePlanes.current} spread={resultSpread} highlighted={highlighted} />
            : plannedView && geometry.status === 'ready'
              ? <SplitPreview meshes={geometry.meshes} box={geometry.box} planes={plannedView.planes} selected={-1} spread={0} showCaps fitParts={plannedView.parts} markers={plannedMarkers ?? undefined} />
            // Connectors go onto the parts of the last result, so the preview shows those parts with the planned positions.
            : tool === 'connectors' && lastResult && !connectorsLocked ? <SplitResultPreview result={lastResult} planes={sourcePlanes.current} spread={0} highlighted={null} markers={connectorMarkers ?? undefined} />
            : geometry.status === 'ready' && settings
            ? <SplitPreview meshes={geometry.meshes} box={geometry.box} planes={tool === 'plane' ? cutPlanes : []} selected={selectedIndex} spread={tool === 'plane' ? settings.spread : 0} showCaps={settings.cap}
              paint={tool === 'color' ? { palette: geometry.palette, selected: colorSelection === 'all' ? null : Number(colorSelection), hovered: colorHover,
                onPick: filament => setColorSelection(current => current === String(filament) ? 'all' : String(filament)) } : undefined} />
            : geometry.status === 'failed'
              ? <p role="alert" className="m-0 p-4 text-small text-[var(--crit)]"><ErrorText error={geometry.error} /></p>
              : <p role="status" className="m-0 p-4 text-small text-[var(--ink-2)]">{t('splitLoadingModel')}</p>}
          </div>
          {resultPhase && canAddConnectors && <button type="button" className={`${catalogActionButton} absolute left-2 top-2 shadow`} disabled={!!saving} onClick={toConnectors}>{t('splitResultAddConnectors')}</button>}
        </div>

        <div className="min-w-0 space-y-3">
          {engine.status === 'loading' && <p role="status" className="m-0 text-small">{t('splitterStarting')}</p>}
          {toolsBlocked && <div role="alert" className="space-y-1">
            <p className="m-0 text-small font-semibold">{t('splitterAreaUnavailableTitle')}</p>
            <p className="m-0 text-small text-[var(--ink-2)]">{t('splitterAreaUnavailableText')}</p>
          </div>}
          {engine.status === 'failed' && !toolsBlocked && <p role="alert" className="m-0 text-small text-[var(--crit)] break-words">{t('splitEngineUnavailable')}</p>}
          {engine.status === 'ready' && !canCut && <p role="alert" className="m-0 text-small text-[var(--crit)]">{t('splitNoCutCommand')}</p>}

          {phase.kind === 'running' && (
            <div role="status" aria-live="polite" className="space-y-2">
              <p className="m-0 text-small font-semibold">{t('splitRunning')}</p>
              <p className="m-0 text-small">{t(STAGES[progress?.stage ?? 'prepare'] ?? 'splitStageCut')}{percent !== null && <span className="tabular-nums"> · {percent} %</span>}</p>
              <progress className="w-full" max={100} value={percent ?? undefined} aria-label={t('splitProgressLabel')} />
            </div>
          )}
          {phase.kind === 'failed' && (
            <div role="alert" className="space-y-2">
              <p className="m-0 text-small font-semibold">{t('splitFailedTitle')}</p>
              <p className="m-0 text-small text-[var(--crit)] break-words"><SplitErrorText error={phase.error} /></p>
              <button type="button" className={catalogActionButton} onClick={showCheck} disabled={running}>{t('splitCheckModel')}</button>
            </div>
          )}

          {phase.kind === 'result' && <div className="space-y-3">
            <label className="block text-small">{t('splitSpread')} · {resultSpread} mm
              <input type="range" min={0} max={box ? Math.max(...sizeOf(box)) : 100} step={0.1} value={resultSpread} onChange={e => setResultSpread(Number(e.target.value))} className="block w-full accent-[var(--accent)]" />
            </label>
            <SplitResultPanel onHighlight={setHighlighted} headingRef={resultHeadingRef} result={phase.result} chosen={chosen} onChosen={setChosen}
              name={name} onName={setName} placeholder={displayName(modelName).replace(/\.[^.]+$/, '')} link={link} onLink={setLink}
              saving={saving} saved={saved} error={saveError ? <SplitErrorText error={saveError} /> : null} onShowInCatalog={onShowInCatalog} />
            {'files' in phase.result && !phase.result.withConnectors && <PartCheckPanel key={phase.result.sessionId} fileId={fileId} sessionId={phase.result.sessionId} files={phase.result.files}
              onResult={acceptResult} onBusy={setOperationBusy} disabled={running || !!saving} />}
          </div>}

          <div hidden={phase.kind === 'result'} className="space-y-3">
            {tool === null && <div><SplitTaskTiles onPick={selectTool} disabled={running || toolsBlocked}
              locked={connectorsLocked ? { connectors: lastResult ? 'splitTaskConnectorsAfterFit' : 'splitTaskConnectorsLocked' } : undefined} /></div>}
            {tool !== null && <div className="flex items-baseline gap-2">
              <button type="button" className="p-0 border-0 bg-transparent text-small text-[var(--accent)] underline cursor-pointer disabled:opacity-50 disabled:cursor-default" onClick={() => selectTool(null)} disabled={running}>{t('splitTaskChange')}</button>
              <h3 className="m-0 text-body font-semibold">{t(TASKS.find(x => x.id === tool)!.label)}</h3>
            </div>}
            <ToolActionContext.Provider value={registry}>
              {TASKS.filter(x => visited.has(x.id)).map(x => <div key={x.id} hidden={tool !== x.id} className="rounded-[3px]">
                <fieldset disabled={running || toolsBlocked || phase.kind === 'result'} className="m-0 p-0 border-0 min-w-0">
                {x.id === 'plane' && (box && settings
                  ? <PlaneCutPanel box={box} settings={settings} onChange={setSettings} />
                  : <p className="m-0 text-small text-[var(--ink-2)]">{t('splitLoadingModel')}</p>)}
                {x.id === 'color' && <ColorSplitPanel fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} palette={geometry.status === 'ready' ? geometry.palette : []} selection={colorSelection} onSelection={setColorSelection} onHover={setColorHover} />}
                {x.id === 'fit' && <FitPanel fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} onPreview={setFitPreview} />}
                {x.id === 'connectors' && <ConnectorsPanel fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} source={lastResult} onPlane={toPlane}
                  active={tool === 'connectors' && phase.kind !== 'result' && phase.kind !== 'running'} onMarkers={setConnectorMarkers} />}
                </fieldset>
              </div>)}
            </ToolActionContext.Provider>
          </div>
        </div>
      </div>
    </div>
  );
  return <>{shell({ body, footer, busy: running || !!saving })}</>;
}
