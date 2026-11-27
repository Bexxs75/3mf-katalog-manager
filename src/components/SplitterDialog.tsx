import { useCallback, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from 'react';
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
import { boundsOf, cutPlaneOf, defaultPlane, sizeOf, type Box } from '../lib/splitPlanes';
import { ErrorText } from '../diagnostics/ErrorText';
import { CatalogActionDialog, catalogActionBase, catalogActionButton } from './CatalogActionDialog';
import { SplitPreview } from './splitter/SplitPreview';
import { PlaneCutPanel, type PlaneCutSettings } from './splitter/PlaneCutPanel';
import { ColorSplitPanel } from './splitter/ColorSplitPanel';
import { FitPanel } from './splitter/FitPanel';
import { ConnectorsPanel } from './splitter/ConnectorsPanel';
import { MeshCheckPanel } from './splitter/MeshCheckPanel';
import { SplitErrorText } from './splitter/useSplitOperation';
import { SplitResultPanel, initialSelection } from './splitter/SplitResultPanel';

type Key = { [K in keyof Translations]: Translations[K] extends string ? K : never }[keyof Translations];
type Tool = 'plane' | 'color' | 'fit' | 'connectors';
const TOOLS: { id: Tool; label: Key }[] = [
  { id: 'plane', label: 'splitToolPlane' },
  { id: 'color', label: 'splitToolColor' },
  { id: 'fit', label: 'splitToolFit' },
  { id: 'connectors', label: 'splitToolConnectors' },
];

type Engine = { status: 'loading' } | { status: 'ready'; info: EngineInfo } | { status: 'failed'; error: AppError };
type Geometry = { status: 'loading' } | { status: 'ready'; meshes: ParsedMesh[]; palette: GeometryColor[]; box: Box; triangles: number } | { status: 'failed'; error: AppError };
type Phase =
  | { kind: 'setup' }
  | { kind: 'running'; progress: SplitProgress | null }
  | { kind: 'failed'; error: AppError }
  | { kind: 'result'; result: SplitOutput };

const primaryButton = `${catalogActionBase} border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink,white)]`;

const STAGES: Record<string, Key> = { prepare: 'splitStagePrepare', read: 'splitStageRead', cut: 'splitStageCut', write: 'splitStageWrite' };

interface Props {
  fileId: string;
  /** File name of the model the dialog was opened for. */
  modelName: string;
  onClose: () => void;
  /** Legacy caller compatibility; the bundled engine needs no installation link. */
  onOpenAddons: () => void;
  /** New catalog models were made from the parts. */
  onSaved?: (saved: SavedParts) => void;
}

/**
 * The "Split model" window: a 3D preview with the cut planes on the left, the
 * tools as tabs on the right. After a cut the result (parts list, saving,
 * export) takes the place of the tabs. Previous sessions remain available for connectors
 * until the dialog closes.
 */
export function SplitterDialog({ fileId, modelName, onClose, onSaved }: Props) {
  const t = useT();
  const id = useId();
  const [engine, setEngine] = useState<Engine>({ status: 'loading' });
  const [geometry, setGeometry] = useState<Geometry>({ status: 'loading' });
  const [attempt, setAttempt] = useState(0);
  const [tool, setTool] = useState<Tool>('plane');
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
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([]);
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
      for (const session of sessionsRef.current) void discardSplit(session).catch(() => {});
    };
  }, []);

  const box = geometry.status === 'ready' ? geometry.box : null;
  const cutPlanes = useMemo(() => (settings && box ? settings.planes.map(p => cutPlaneOf(p, box)) : []), [settings, box]);
  const selectedIndex = settings ? Math.max(0, settings.planes.findIndex(p => p.id === settings.selectedId)) : 0;
  const canCut = engine.status === 'ready' && engine.info.commands.includes('cut_plane');
  const running = phase.kind === 'running' || operationBusy;

  const retry = useCallback(() => { closeRef.current?.focus(); setAttempt(n => n + 1); }, []);

  const startCut = () => {
    if (!settings || !canCut) return;
    setSaved(null);
    setSaveError(null);
    setPhase({ kind: 'running', progress: null });
    cutPlane(fileId, cutPlanes, settings.cap, progress => setPhase(p => (p.kind === 'running' ? { kind: 'running', progress } : p))).then(result => {
      if (!mountedRef.current) { void discardSplit(result.sessionId).catch(() => {}); return; }
      sessionsRef.current.add(result.sessionId);
      setLastResult(result);
      setChosen(initialSelection(result.parts, settings.keep));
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
    setLastResult(result);
    setChosen('files' in result ? new Set(result.files.map((_, index) => index)) : initialSelection(result.parts, 'both'));
    setSaved(null); setSaveError(null);
    setPhase({ kind: 'result', result });
    requestAnimationFrame(() => resultHeadingRef.current?.focus());
  }, []);

  const backToSettings = () => {
    setPhase({ kind: 'setup' });
    requestAnimationFrame(() => tabRefs.current[TOOLS.findIndex(x => x.id === tool)]?.focus());
  };

  const save = (target: 'catalog' | 'export') => {
    if (phase.kind !== 'result' || !chosen.size) return;
    const indices = [...chosen].sort((a, b) => a - b);
    setSaving(target);
    setSaveError(null);
    const job = target === 'catalog'
      ? saveSplitToCatalog(phase.result.sessionId, indices, format, link, name.trim())
      : exportSplitParts(phase.result.sessionId, indices, format, name.trim());
    job.then(done => {
      if (!done) return;
      setSaved(done);
      if (target === 'catalog') onSaved?.(done);
    }, error => setSaveError(toAppError(error))).finally(() => setSaving(null));
  };

  const onTabKey = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const last = TOOLS.length - 1;
    const next = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? (index === last ? 0 : index + 1)
      : event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? (index === 0 ? last : index - 1)
        : event.key === 'Home' ? 0 : event.key === 'End' ? last : null;
    if (next === null) return;
    event.preventDefault();
    setTool(TOOLS[next].id);
    tabRefs.current[next]?.focus();
  };

  const size = box ? sizeOf(box).map(v => Math.round(v)).join(' × ') : null;
  const progress = phase.kind === 'running' ? phase.progress : null;
  const percent = progress?.total ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : null;

  const footer = (
    <div className="flex flex-wrap items-center justify-end gap-2">
      {phase.kind === 'result' && !running ? (
        <>
          <button type="button" className={catalogActionButton} onClick={backToSettings} disabled={!!saving || running}>{t('splitBackToSettings')}</button>
          <span className="flex-1" />
          <fieldset className="m-0 p-0 border-0 flex items-center gap-3 text-small">
            <legend className="sr-only">{t('splitFormat')}</legend>
            {(['3mf', 'stl'] as PartFormat[]).map(f => (
              <label key={f} className="flex items-center gap-1" title={t(f === '3mf' ? 'splitFormat3mfHint' : 'splitFormatStlHint')}>
                <input type="radio" name={`${id}-format`} checked={format === f} onChange={() => setFormat(f)} />
                {f.toUpperCase()}
              </label>
            ))}
          </fieldset>
          <button type="button" className={catalogActionButton} disabled={!chosen.size || !!saving} onClick={() => save('export')}>{t('splitExport')}</button>
          <button type="button" className={primaryButton} disabled={!chosen.size || !!saving} onClick={() => save('catalog')}>{t('splitSaveToCatalog')}</button>
        </>
      ) : (
        <>
          {(engine.status === 'failed' || geometry.status === 'failed') && <button type="button" className={catalogActionButton} onClick={retry}>{t('splitterRetry')}</button>}
          {running
            ? <button type="button" className={catalogActionButton} onClick={() => void cancelSplit()}>{t('splitCancelRun')}</button>
            : tool === 'plane' ? <button ref={setupFocusRef} type="button" className={primaryButton} onClick={startCut}
              disabled={tool !== 'plane' || !canCut || !settings || geometry.status !== 'ready'}>{t('splitRun')}</button> : null}
        </>
      )}
      <button ref={closeRef} type="button" data-initial-focus className={catalogActionButton} onClick={onClose} disabled={running || !!saving}>{t('splitterClose')}</button>
    </div>
  );

  return (
    <CatalogActionDialog title={t('splitTitle')} onClose={onClose} busy={running || !!saving} wide="xl" footer={footer}>
      <MeshCheckPanel fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} disabled={running || !!saving} />
      <p className="m-0 text-small text-[var(--ink-2)] break-words">
        {displayName(modelName)}
        {size && <> · <span className="tabular-nums">{size} mm</span></>}
        {geometry.status === 'ready' && <> · <span className="tabular-nums">{t('splitTriangles').replace('{0}', geometry.triangles.toLocaleString())}</span></>}
        {' · '}{t('splitOriginalUnchanged')}
      </p>

        <div className="grid gap-4 md:grid-cols-[minmax(0,1fr)_minmax(320px,400px)]">
          <div className="min-h-[300px] md:min-h-[460px] rounded-[3px] border border-[var(--line)] overflow-hidden">
            {geometry.status === 'ready' && settings
              ? <SplitPreview meshes={geometry.meshes} box={geometry.box} planes={tool === 'plane' && !(phase.kind === 'result' && 'files' in phase.result) ? cutPlanes : []} selected={selectedIndex} spread={tool === 'plane' ? settings.spread : 0} showCaps={settings.cap} />
              : geometry.status === 'failed'
                ? <p role="alert" className="m-0 p-4 text-small text-[var(--crit)]"><ErrorText error={geometry.error} /></p>
                : <p role="status" className="m-0 p-4 text-small text-[var(--ink-2)]">{t('splitLoadingModel')}</p>}
          </div>

          <div className="min-w-0 space-y-3">
            {engine.status === 'loading' && <p role="status" className="m-0 text-small">{t('splitterStarting')}</p>}
            {engine.status === 'failed' && <p role="alert" className="m-0 text-small text-[var(--crit)] break-words">{t('splitEngineUnavailable')}</p>}
            {engine.status === 'ready' && !canCut && <p role="alert" className="m-0 text-small text-[var(--crit)]">{t('splitNoCutCommand')}</p>}

            {phase.kind === 'running' && (
              <div role="status" aria-live="polite" className="space-y-2">
                <p className="m-0 text-small font-semibold">{t('splitRunning')}</p>
                <p className="m-0 text-small">{t(STAGES[progress?.stage ?? 'prepare'] ?? 'splitStageCut')}{percent !== null && <span className="tabular-nums"> · {percent} %</span>}</p>
                <progress className="w-full" max={100} value={percent ?? undefined} aria-label={t('splitProgressLabel')} />
              </div>
            )}
            {phase.kind === 'failed' && (
              <div role="alert" className="space-y-1">
                <p className="m-0 text-small font-semibold">{t('splitFailedTitle')}</p>
                <p className="m-0 text-small text-[var(--crit)] break-words"><SplitErrorText error={phase.error} /></p>
              </div>
            )}

            {phase.kind === 'result' ? (
              <SplitResultPanel headingRef={resultHeadingRef} result={phase.result} chosen={chosen} onChosen={setChosen}
                name={name} onName={setName} placeholder={displayName(modelName).replace(/\.[^.]+$/, '')} link={link} onLink={setLink}
                saving={saving} saved={saved} error={saveError ? <SplitErrorText error={saveError} /> : null} />
            ) : (
              <>
                <div role="tablist" aria-label={t('splitToolsLabel')} className="grid grid-cols-2 border border-[var(--line-strong)] rounded-[3px] overflow-hidden">
                  {TOOLS.map((x, n) => (
                    <button key={x.id} ref={el => { tabRefs.current[n] = el; }} type="button" role="tab" id={`${id}-tab-${x.id}`}
                      aria-selected={tool === x.id} aria-controls={`${id}-panel-${x.id}`} tabIndex={tool === x.id ? 0 : -1}
                      onClick={() => setTool(x.id)} onKeyDown={e => onTabKey(e, n)} disabled={running}
                      className={`min-h-9 px-2 py-1 text-small font-semibold text-left border-[var(--line)] ${n % 2 === 0 ? 'border-r' : ''} ${n < 2 ? 'border-b' : ''} ${tool === x.id ? 'bg-[var(--panel)] text-[var(--ink)] shadow-[inset_3px_0_0_var(--accent)]' : 'bg-[var(--panel-2)] text-[var(--ink-2)]'}`}>
                      <span className="text-caption text-[var(--ink-3)] mr-1">{n + 1}</span>{t(x.label)}
                    </button>
                  ))}
                </div>
                <div role="tabpanel" id={`${id}-panel-${tool}`} aria-labelledby={`${id}-tab-${tool}`} tabIndex={0} className="rounded-[3px] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]">
                  <fieldset disabled={running} className="m-0 p-0 border-0 min-w-0">
                  {tool === 'plane' && (box && settings
                    ? <fieldset disabled={running} className="m-0 p-0 border-0"><PlaneCutPanel box={box} settings={settings} onChange={setSettings} /></fieldset>
                    : <p className="m-0 text-small text-[var(--ink-2)]">{t('splitLoadingModel')}</p>)}
                  {tool === 'color' && <ColorSplitPanel fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} palette={geometry.status === 'ready' ? geometry.palette : []} />}
                  {tool === 'fit' && <FitPanel fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} />}
                  {tool === 'connectors' && <ConnectorsPanel fileId={fileId} onResult={acceptResult} onBusy={setOperationBusy} source={lastResult} chosen={chosen} onPlane={() => { setTool('plane'); requestAnimationFrame(() => tabRefs.current[0]?.focus()); }} />}
                  </fieldset>
                </div>
              </>
            )}
          </div>
        </div>
    </CatalogActionDialog>
  );
}
