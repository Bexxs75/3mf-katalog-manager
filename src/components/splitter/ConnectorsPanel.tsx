import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { platesOf, runSplitOp, type SplitOutput } from '../../lib/api/splitter';
import { toAppError, type AppError } from '../../lib/errors';
import {
  autoSize, connectorSettings, extentAlong, facePairs, FIT_CLEARANCE_MM, markersOf, maxTiltDeg, MAX_TILT_DEG, requestParts, sourcePartsOf,
  type ConnectorChoice, type ConnectorFit, type ConnectorKind, type ConnectorMarker,
} from '../../lib/connectorPlan';
import { extentOnBed, rowsOf3mf } from '../../lib/fitPlanView';
import type { Vec3 } from '../../lib/splitPlanes';
import { catalogActionButton } from '../CatalogActionDialog';
import { Icon, type IconName } from '../Icon';
import { isValidDecimal } from './DecimalField';
import { Advanced, fieldClass, NumberField } from './ToolFields';
import { useNumberFormat } from './useFormat';
import { useToolAction } from './ToolAction';
import { TILE_ICON_SIZE, TILE_ICON_STROKE } from './SplitTaskTiles';
import { fileResult, OperationStatus, SplitErrorText, useSplitOperation, type TextKey, type ToolProps } from './useSplitOperation';

/** Waits this long after the last change before asking the engine for the positions again. */
const PLAN_DELAY_MS = 350;

const limits = {
  tilt: { min: 0, max: MAX_TILT_DEG, step: 0.1 },
  size: { min: 2, max: 60, step: 0.1 },
  length: { min: 1.5, max: 60, step: 0.1 },
  rim: { min: 0.4, max: 30, step: 0.1 },
  edge: { min: 0, max: 60, step: 0.1 },
  clearance: { min: 0, max: 1, step: 0.05 },
  area: { min: 0.1, step: 0.1 },
  count: { min: 1, max: 64, step: 1 },
  spacing: { min: 0, step: 0.1 },
  wall: { min: 0, step: 0.1 },
};

type Plan = { status: 'idle' } | { status: 'running' } | { status: 'ready'; markers: ConnectorMarker[]; faces: number; tiltDeg: number } | { status: 'failed'; error: AppError };

export const KINDS: { id: ConnectorKind; label: TextKey; hint: TextKey; icon: IconName }[] = [
  { id: 'pin', label: 'splitConnKindPin', hint: 'splitConnKindPinHint', icon: 'conn-pin' },
  { id: 'dowel', label: 'splitConnKindDowel', hint: 'splitConnKindDowelHint', icon: 'conn-dowel' },
  { id: 'rim', label: 'splitConnKindRim', hint: 'splitConnKindRimHint', icon: 'conn-rim' },
];
export const FITS: { id: ConnectorFit; label: TextKey }[] = [
  { id: 'loose', label: 'splitConnFitLoose' }, { id: 'normal', label: 'splitConnFitNormal' }, { id: 'tight', label: 'splitConnFitTight' },
];

/** A picture tile that holds a visually hidden radio button. */
export const tile = 'relative flex gap-2 items-start p-2 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] cursor-pointer hover:border-[var(--accent)] has-[:checked]:border-[var(--accent)] has-[:checked]:bg-[var(--accent-soft)] has-[:focus-visible]:outline has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-[var(--accent)]';

/**
 * Connectors for all cut faces of the last result in one run: the kind as three pictures, the fit
 * as three steps, the size taken from the faces. Everything else waits under "Advanced". While the
 * panel is open, the engine plans the positions and the preview shows them before anything is cut.
 */
export function ConnectorsPanel({ fileId, onResult, onBusy, source, onPlane, active = true, onMarkers, canTilt = false }: ToolProps & {
  source: SplitOutput | null; onPlane: () => void;
  /** The engine can tilt connectors (`connector_tilt`); older engines reject the fields, so without it they are never sent. */
  canTilt?: boolean;
  /** Plan only while the panel is shown; a hidden panel must not occupy the engine. */
  active?: boolean;
  onMarkers?: (markers: ConnectorMarker[] | null) => void;
}) {
  const t = useT();
  const num = useNumberFormat();
  const id = useId();
  const operation = useSplitOperation(fileId, onBusy);
  const parts = useMemo(() => sourcePartsOf(source), [source]);
  const sizes = useMemo(() => parts.map((part, index): Vec3 | null => {
    if (!source) return null;
    if ('files' in source) return source.fileInfo?.find(info => info.file === part.file)?.sizeMm ?? null;
    const p = source.parts[index];
    return [0, 1, 2].map(k => p.bboxMax[k] - p.bboxMin[k]) as Vec3;
  }), [parts, source]);
  const allPairs = useMemo(() => facePairs(parts), [parts]);
  const [excluded, setExcluded] = useState<Set<string>>(new Set());
  const [kind, setKind] = useState<ConnectorKind>('pin');
  const [fit, setFit] = useState<ConnectorFit>('normal');
  const [shape, setShape] = useState<ConnectorChoice['shape']>('cylinder');
  const [withRim, setWithRim] = useState(false);
  const [customSize, setCustomSize] = useState(false);
  const [custom, setCustom] = useState<ConnectorChoice['custom']>({});
  const [autoCount, setAutoCount] = useState(true);
  const [count, setCount] = useState(2);
  const [area, setArea] = useState(4);
  const [wall, setWall] = useState(1.2);
  const [spacing, setSpacing] = useState(2);
  const [tilted, setTilted] = useState(false);
  const [tiltAuto, setTiltAuto] = useState(true);
  const [tilt, setTilt] = useState(20);
  useEffect(() => { setExcluded(new Set()); }, [source]);

  const pairs = allPairs.filter(pair => !excluded.has(pair.capA));
  // A part on the bed has its box in bed coordinates; the face normal is turned onto the bed first.
  const extent = (i: number, normal: Vec3) => {
    const size = sizes[i];
    if (!size) return Infinity;
    const placement = parts[i].placement;
    return placement ? extentOnBed(size, rowsOf3mf(placement), normal) : extentAlong(size, normal);
  };
  const thickness = Math.min(Infinity, ...pairs.flatMap(pair => [pair.partA, pair.partB].map(i => extent(i, pair.normal))));
  const auto = autoSize(pairs.length ? Math.min(...pairs.map(pair => pair.areaMm2)) : 0, thickness);
  // Clearances follow the fit until the user types an own value.
  const hasPeg = kind !== 'rim';
  const choice: ConnectorChoice = {
    kind, fit, shape, withRim,
    // Rim-only requests still require peg settings. Use defaults for the hidden controls.
    count: hasPeg && !autoCount ? { kind: 'fixed', count } : { kind: 'area', cm2: hasPeg ? area : 4 },
    minWallMm: wall, minSpacingMm: hasPeg ? spacing : 2,
    axis: canTilt && tilted ? 'tilted' : 'normal', tiltDeg: tiltAuto ? null : tilt,
    custom: {
      ...(customSize && custom),
      ...(!hasPeg && { sizeMm: auto.sizeMm, lengthMm: auto.lengthMm }),
      clearanceMm: custom.clearanceMm, axialClearanceMm: custom.axialClearanceMm,
    },
  };
  const settings = connectorSettings(choice, auto);
  const usable = parts.filter(part => part.file && part.partId);
  // After fitting, the engine lays the parts on the same printer's bed again.
  const fitted = source && 'files' in source ? source.fit : undefined;
  const ready = !!source && pairs.length > 0 && usable.length >= 2 && (!('files' in source && source.placedOnBed) || !!fitted);
  const showTilt = canTilt && hasPeg;
  const clearance = settings.spec.clearanceMm;
  const axial = settings.spec.axialClearanceMm ?? clearance;
  const { rim, spec } = settings;
  const advancedValid = isValidDecimal(clearance, limits.clearance) && isValidDecimal(axial, limits.clearance)
    && isValidDecimal(wall, limits.wall)
    && (!hasPeg || (isValidDecimal(spec.sizeMm, limits.size) && isValidDecimal(spec.lengthMm, limits.length)
      && isValidDecimal(spacing, limits.spacing) && (autoCount ? isValidDecimal(area, limits.area) : isValidDecimal(count, limits.count))))
    && (!rim || (isValidDecimal(rim.widthMm, limits.rim) && isValidDecimal(rim.heightMm, limits.rim) && isValidDecimal(rim.edgeDistanceMm, limits.edge)));
  const fieldsValid = advancedValid && (!showTilt || !tilted || tiltAuto || isValidDecimal(tilt, limits.tilt));
  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    const advanced = form.current?.querySelector('details');
    if (!advancedValid && advanced) advanced.open = true;
  }, [advancedValid]);
  const request = ready && fieldsValid ? {
    parts: requestParts(source.sessionId, usable),
    pairs: pairs.map(({ capA, capB }) => ({ capA, capB })),
    ...settings,
    ...(fitted && { printerId: fitted.printerId, marginMm: fitted.marginMm, upright: fitted.upright, ...(fitted.partGapMm !== undefined && { partGapMm: fitted.partGapMm }) }),
  } : null;
  const requestKey = request ? JSON.stringify(request) : '';

  // Plan the positions shortly after the last change; the run waits for a plan still on its way.
  const [plan, setPlan] = useState<Plan>({ status: 'idle' });
  const planning = useRef<Promise<unknown>>(Promise.resolve());
  const onMarkersRef = useRef(onMarkers);
  onMarkersRef.current = onMarkers;
  useEffect(() => {
    if (!active || !request || operation.busy) { setPlan({ status: 'idle' }); onMarkersRef.current?.(null); return; }
    let current = true;
    setPlan({ status: 'running' });
    const timer = setTimeout(() => {
      const job = planning.current.then(() => current ? runSplitOp(fileId, 'plan_connectors', request, () => {}) : null);
      planning.current = job.catch(() => {});
      job.then(response => {
        if (!current || !response) return;
        const plan = { pairs: response.result?.pairs ?? [] };
        const markers = markersOf(plan, request.spec.sizeMm, request.spec.lengthMm);
        setPlan({ status: 'ready', markers, faces: plan.pairs.length, tiltDeg: maxTiltDeg(plan) });
        onMarkersRef.current?.(markers);
      }, error => {
        if (!current) return;
        setPlan({ status: 'failed', error: toAppError(error) });
        onMarkersRef.current?.(null);
      });
    }, PLAN_DELAY_MS);
    return () => { current = false; clearTimeout(timer); };
    // The key stands for the request; the object itself is new on every render.
  }, [active, requestKey, fileId, operation.busy]);
  useEffect(() => () => onMarkersRef.current?.(null), []);

  // An engine refusal (face too small, socket breaks through) would fail the run the same way.
  const refused = plan.status === 'failed' && plan.error.message === 'splitterFailed';
  async function run() {
    if (!request || refused || !fieldsValid) return;
    await planning.current;
    const response = await operation.run('add_connectors', request);
    if (response) { const result = fileResult(response); if (result) onResult({ ...result, withConnectors: true, plates: platesOf(response.result.parts) }); }
  }
  const embedded = useToolAction('connectors', operation.busy || !ready || refused || !fieldsValid, () => void run());

  if (!source) return <div className="space-y-3 text-small"><p>{t('splitFirstCut')}</p><button className={catalogActionButton} onClick={onPlane}>{t('splitToolPlane')}</button></div>;
  if ('files' in source && source.placedOnBed && !fitted) return <div className="space-y-3 text-small"><p role="note">{t('splitConnAfterFit')}</p><button className={catalogActionButton} onClick={onPlane}>{t('splitToolPlane')}</button></div>;

  const mm = (v: number) => Number.isNaN(v) ? '–' : num(v, 1);
  const sizeText = [
    kind !== 'rim' && t('splitConnPegSummary').replace('{0}', mm(settings.spec.sizeMm)).replace('{1}', mm(settings.spec.lengthMm)),
    rim && t('splitConnRimSummary').replace('{0}', mm(rim.widthMm)).replace('{1}', mm(rim.heightMm)),
  ].filter(Boolean).join(' · ');
  const setValue = (key: keyof ConnectorChoice['custom']) => (value: number) => setCustom(previous => ({ ...previous, [key]: value }));
  const partName = (index: number) => t('splitSimplePart').replace('{0}', String('files' in source ? source.files.indexOf(parts[index].file) + 1 : index + 1));

  return <div className="space-y-3 text-small">
    <p className="m-0 text-[var(--ink-2)]">{t('splitConnIntroAll')}</p>
    {fitted && <p role="note" className="m-0">{t('splitConnAfterFitBed')}</p>}
    {!allPairs.length && <p role="note" className="m-0">{t('splitCapsMissing')}</p>}
    <OperationStatus {...operation} />
    <form ref={form} onSubmit={e => { e.preventDefault(); void run(); }}>
      <fieldset disabled={operation.busy} className="border-0 p-0 m-0 min-w-0 space-y-3">
        <fieldset className="border-0 p-0 m-0 min-w-0">
          <legend className="mb-1 font-semibold">{t('splitConnKind')}</legend>
          <div className="grid gap-2 grid-cols-1 sm:grid-cols-3 md:grid-cols-1 lg:grid-cols-3">
            {KINDS.map(k => <label key={k.id} className={`${tile} lg:flex-col lg:items-center lg:text-center`}>
              <input type="radio" className="sr-only" name={`${id}-kind`} value={k.id} checked={kind === k.id} onChange={() => setKind(k.id)} aria-labelledby={`${id}-${k.id}-name`} aria-describedby={`${id}-${k.id}`} />
              <Icon name={k.icon} size={TILE_ICON_SIZE} strokeWidth={TILE_ICON_STROKE} className="text-[var(--ink)]" />
              <span className="min-w-0"><span id={`${id}-${k.id}-name`} className="block font-semibold">{t(k.label)}</span>
                <span id={`${id}-${k.id}`} className="block text-caption text-[var(--ink-2)]">{t(k.hint)}</span></span>
            </label>)}
          </div>
        </fieldset>
        <fieldset className="border-0 p-0 m-0 min-w-0">
          <legend className="mb-1 font-semibold">{t('splitConnFit')}</legend>
          <div className="flex flex-wrap gap-2">
            {FITS.map(f => <label key={f.id} className={`${tile} flex-1 min-w-[6.5rem] flex-col !gap-0`}>
              <input type="radio" className="sr-only" name={`${id}-fit`} checked={fit === f.id} aria-labelledby={`${id}-${f.id}-name`} aria-describedby={`${id}-${f.id}`} onChange={() => { setFit(f.id); setCustom(({ clearanceMm: _c, axialClearanceMm: _a, ...rest }) => rest); }} />
              <span id={`${id}-${f.id}-name`} className="font-semibold">{t(f.label)}</span>
              <span id={`${id}-${f.id}`} className="text-caption text-[var(--ink-2)] tabular-nums">{t('splitConnFitGap').replace('{0}', num(FIT_CLEARANCE_MM[f.id], 1))}</span>
            </label>)}
          </div>
          <p className="m-0 mt-1 text-caption text-[var(--ink-2)]">{t('splitConnFitNote')}</p>
        </fieldset>
        {showTilt && <fieldset className="border-0 p-0 m-0 min-w-0">
          <legend className="mb-1 font-semibold">{t('splitConnAxis')}</legend>
          <div className="flex flex-wrap gap-2">
            {([false, true] as const).map(isTilted => <label key={String(isTilted)} className={`${tile} flex-1 min-w-[8rem] items-center`}>
              <input type="radio" className="sr-only" name={`${id}-axis`} checked={tilted === isTilted} aria-labelledby={`${id}-axis-${isTilted}-name`} aria-describedby={`${id}-axis-${isTilted}`} onChange={() => setTilted(isTilted)} />
              {/* Upright is the plain pin; tilted is the same pin leaning over. */}
              <Icon name={isTilted ? 'conn-tilt' : 'conn-pin'} size={32} strokeWidth={TILE_ICON_STROKE} className="text-[var(--ink)]" />
              <span className="min-w-0"><span id={`${id}-axis-${isTilted}-name`} className="block font-semibold">{t(isTilted ? 'splitConnAxisTilted' : 'splitConnAxisNormal')}</span>
                <span id={`${id}-axis-${isTilted}`} className="block text-caption text-[var(--ink-2)]">{t(isTilted ? 'splitConnAxisTiltedHint' : 'splitConnAxisNormalHint')}</span></span>
            </label>)}
          </div>
          {tilted && <div className="space-y-1 mt-2">
            <label className="flex gap-2"><input type="radio" name={`${id}-tilt`} checked={tiltAuto} onChange={() => setTiltAuto(true)} />{t('splitConnTiltAuto')}</label>
            <label className="flex gap-2"><input type="radio" name={`${id}-tilt`} checked={!tiltAuto} onChange={() => setTiltAuto(false)} />{t('splitConnTiltFixed')}</label>
            {!tiltAuto && <div className="space-y-1 pl-6">
              <input type="range" className="w-full accent-[var(--accent)]" min={0} max={MAX_TILT_DEG} step={5} value={Number.isFinite(tilt) ? Math.min(MAX_TILT_DEG, Math.max(0, Math.round(tilt / 5) * 5)) : 0}
                aria-label={t('splitConnTiltAngle')} onChange={e => setTilt(e.target.valueAsNumber)} />
              <NumberField label={t('splitConnTiltAngle')} value={tilt} onChange={setTilt} {...limits.tilt} unit="°" />
            </div>}
          </div>}
        </fieldset>}
        {ready && <p className="m-0">{t(customSize ? 'splitConnCustomSize' : 'splitConnAutoSize').replace('{0}', sizeText)}</p>}
        {(ready || !fieldsValid) && <div aria-live="polite" className="min-h-5">
          {!fieldsValid && <p role="status" className="m-0 text-[var(--crit)]">{t('splitInvalidNumber')}</p>}
          {plan.status === 'running' && <p role="status" className="m-0 text-[var(--ink-2)]">{t('splitConnPlanning')}</p>}
          {plan.status === 'ready' && <p role="status" className="m-0">{kind === 'rim'
            ? t('splitConnPlanRim').replace('{0}', String(plan.faces))
            : t('splitConnPlanCount').replace('{0}', String(plan.markers.length)).replace('{1}', String(plan.faces))}</p>}
          {plan.status === 'ready' && plan.tiltDeg > 0.5 && <p role="status" className="m-0">{t(tiltAuto ? 'splitConnPlanTilt' : 'splitConnPlanTiltFixed').replace('{0}', String(Math.round(plan.tiltDeg)))}</p>}
          {plan.status === 'ready' && plan.tiltDeg > 0.5 && (kind === 'dowel' || plan.tiltDeg > 30) && <p role="note" className="m-0 mt-1 text-caption text-[var(--ink-2)]">{t(kind === 'dowel' ? 'splitConnTiltDowelNote' : 'splitConnTiltPinNote')}</p>}
          {plan.status === 'failed' && <p role="alert" className="m-0 text-[var(--crit)] break-words">{refused && <>{t('splitConnPlanFailed')} </>}<SplitErrorText error={plan.error} /></p>}
          {plan.status === 'failed' && canTilt && showTilt && !tilted && plan.error.message === 'splitterFailed' && plan.error.params?.[0] === 'splitterErrConnectorCollision' && <div className="mt-1 space-y-1">
            <p className="m-0 text-[var(--ink-2)]">{t('splitConnTryTiltHint')}</p>
            <button type="button" className={catalogActionButton} onClick={() => { setTilted(true); setTiltAuto(true); }}>{t('splitConnTryTilt')}</button>
          </div>}
        </div>}
        <Advanced label={t('splitConnAdvanced')}>
          <div className="space-y-3">
            {allPairs.length > 0 && <fieldset className="border-0 p-0 m-0 min-w-0">
              <legend className="mb-1">{t('splitConnFaces')} · {t('splitConnFacesSummary').replace('{0}', String(pairs.length)).replace('{1}', String(allPairs.length))}</legend>
              <ul className="list-none m-0 p-0 space-y-1">{allPairs.map((pair, index) => <li key={pair.capA}>
                <label className="flex items-start gap-2"><input type="checkbox" checked={!excluded.has(pair.capA)} onChange={e => setExcluded(previous => {
                  const next = new Set(previous); if (e.target.checked) next.delete(pair.capA); else next.add(pair.capA); return next;
                })} /><span>{t('splitCutFace').replace('{0}', String(index + 1))} · {num(pair.areaMm2 / 100, 1)} cm² · {partName(pair.partA)} ↔ {partName(pair.partB)}</span></label>
              </li>)}</ul>
            </fieldset>}
            <fieldset className="border-0 p-0 m-0 min-w-0 space-y-1"><legend className="mb-1">{t('splitConnSizeMode')}</legend>
              <label className="flex gap-2"><input type="radio" name={`${id}-size`} checked={!customSize} onChange={() => setCustomSize(false)} />{t('splitConnSizeAuto')}</label>
              <label className="flex gap-2"><input type="radio" name={`${id}-size`} checked={customSize} onChange={() => { setCustomSize(true); setCustom(previous => ({ ...auto, ...previous })); }} />{t('splitConnSizeCustom')}</label>
            </fieldset>
            {kind !== 'rim' && <>
              <NumberField label={t('splitConnSize')} value={settings.spec.sizeMm} onChange={customSize ? setValue('sizeMm') : undefined} disabled={!customSize} {...limits.size} unit="mm" />
              <NumberField label={t('splitConnLength')} value={settings.spec.lengthMm} onChange={customSize ? setValue('lengthMm') : undefined} disabled={!customSize} {...limits.length} unit="mm" />
            </>}
            {rim && <>
              <NumberField label={t('splitRimWidth')} value={rim.widthMm} onChange={customSize ? setValue('rimWidthMm') : undefined} disabled={!customSize} {...limits.rim} unit="mm" />
              <NumberField label={t('splitRimHeight')} value={rim.heightMm} onChange={customSize ? setValue('rimHeightMm') : undefined} disabled={!customSize} {...limits.rim} unit="mm" />
              <NumberField label={t('splitRimEdge')} value={rim.edgeDistanceMm} onChange={customSize ? setValue('rimEdgeMm') : undefined} disabled={!customSize} {...limits.edge} unit="mm" />
            </>}
            <NumberField label={t('splitConnClearance')} value={clearance} onChange={setValue('clearanceMm')} {...limits.clearance} unit="mm" />
            <NumberField label={t('splitConnAxialClearance')} value={axial} onChange={setValue('axialClearanceMm')} {...limits.clearance} unit="mm" />
            {kind !== 'rim' && <>
              <label className="block">{t('splitConnShape')}<select className={`${fieldClass} w-full mt-1`} value={shape} onChange={e => setShape(e.target.value as typeof shape)}>
                <option value="cylinder">{t('splitConnCylinder')}</option><option value="triangular_prism">{t('splitConnTriangle')}</option><option value="cuboid">{t('splitConnCuboid')}</option>
              </select></label>
              <label className="flex gap-2"><input type="checkbox" checked={withRim} onChange={e => setWithRim(e.target.checked)} />{t('splitConnWithRim')}</label>
              <fieldset className="border-0 p-0 m-0 space-y-1"><legend className="mb-1">{t('splitConnCount')}</legend>
                <label className="flex gap-2"><input type="radio" name={`${id}-count`} checked={autoCount} onChange={() => setAutoCount(true)} />{t('splitConnAuto')}</label>
                <label className="flex gap-2"><input type="radio" name={`${id}-count`} checked={!autoCount} onChange={() => setAutoCount(false)} />{t('splitConnFixed')}</label>
              </fieldset>
              {autoCount ? <NumberField label={t('splitConnAreaPer')} value={area} onChange={setArea} {...limits.area} unit="cm²" /> : <NumberField label={t('splitConnCount')} value={count} onChange={setCount} {...limits.count} />}
              <NumberField label={t('splitConnSpacing')} value={spacing} onChange={setSpacing} {...limits.spacing} unit="mm" />
            </>}
            <NumberField label={t('splitConnMinWall')} value={wall} onChange={setWall} {...limits.wall} unit="mm" />
            {rim && <p role="note" className="m-0 text-[var(--ink-2)]">{t('splitRimNote')}</p>}
          </div>
        </Advanced>
        <p className="m-0 text-[var(--ink-2)]">{t('splitConnScopeAll')}</p>
        {!embedded && <button className={catalogActionButton} type="submit" disabled={!ready || refused || !fieldsValid}>{t('splitSetConnectors')}</button>}
      </fieldset>
    </form>
  </div>;
}
