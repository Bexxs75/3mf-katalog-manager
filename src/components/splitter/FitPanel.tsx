import { useEffect, useId, useRef, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { hasBuildVolume } from '../../lib/planeDrag';
import { listPrinters } from '../../lib/api/printers';
import { discardSplit, MIN_PART_GAP_MM, platesOf, type FitResult, type FitSource } from '../../lib/api/splitter';
import type { Printer } from '../../types';
import { toAppError, type AppError } from '../../lib/errors';
import {
  connectorReasonKey, connectorSettings, facePairs, fitConnectorParts, FIT_CLEARANCE_MM, markersOf, requestParts, simpleChoice,
  type ConnectorFit, type ConnectorKind, type ConnectorMarker,
} from '../../lib/connectorPlan';
import { fitAutoSize } from '../../lib/fitPlanView';
import { catalogActionButton } from '../CatalogActionDialog';
import { Icon } from '../Icon';
import { FITS, KINDS, tile } from './ConnectorsPanel';
import { fieldClass, NumberField } from './ToolFields';
import { useNumberFormat } from './useFormat';
import { useToolAction } from './ToolAction';
import { fileResult, OperationStatus, SplitErrorText, useSplitOperation, type TextKey, type ToolProps } from './useSplitOperation';

/** What the preview shows while the fit is planned: the plan, the connectors on it and the bed. */
export interface FitPreview { result: FitResult; markers: ConnectorMarker[] | null; bed?: { width: number; depth: number; round: boolean } }

export function FitPanel({ fileId, onResult, onBusy, onPreview, onPrinter }: ToolProps & { onPreview?: (preview: FitPreview | null) => void; onPrinter?: (printerId: string) => void }) {
  const t = useT();
  const num = useNumberFormat();
  const mm = (value: number | null) => (value === null ? '–' : num(value, 1));
  const id = useId();
  const operation = useSplitOperation(fileId, onBusy);
  const [printers, setPrinters] = useState<Printer[] | null>(null);
  const [loadError, setLoadError] = useState<AppError | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [printerId, setPrinterId] = useState('');
  const [margin, setMargin] = useState(2);
  const [partGap, setPartGap] = useState(2);
  const [orientation, setOrientation] = useState<'free' | 'fixed'>('free');
  const [withConnectors, setWithConnectors] = useState(false);
  const [kind, setKind] = useState<ConnectorKind>('pin');
  const [fit, setFit] = useState<ConnectorFit>('normal');
  const [plan, setPlan] = useState<FitResult | null>(null);
  // A new plan is written below the settings, often below the visible part of the sidebar: it is scrolled into view.
  const planRef = useRef<HTMLElement>(null);
  useEffect(() => { if (plan) planRef.current?.scrollIntoView?.({ block: 'nearest', behavior: 'smooth' }); }, [plan]);
  useEffect(() => {
    let current = true;
    setLoadError(null);
    listPrinters().then(rows => { if (current) { setPrinters(rows); setPrinterId((rows.find(hasBuildVolume) ?? rows[0])?.id ?? ''); } }, e => { if (current) setLoadError(toAppError(e)); });
    return () => { current = false; };
  }, [attempt]);
  // "Where to split?" checks the model against the printer picked here.
  const onPrinterRef = useRef(onPrinter);
  onPrinterRef.current = onPrinter;
  useEffect(() => { if (printerId) onPrinterRef.current?.(printerId); }, [printerId]);
  const printer = printers?.find(p => p.id === printerId);
  const dimensions = !!printer && hasBuildVolume(printer);
  const marginValid = Number.isFinite(margin) && margin >= 0 && margin <= 20 && Number.isFinite(partGap) && partGap >= 0 && partGap <= 50;
  const allFit = plan !== null && plan.plans.every(p => p.plan.allFit);
  const blocked = withConnectors && !!plan?.connectors?.error;
  const cannotRun = !dimensions || !marginValid || !!plan?.alreadyFits || (plan !== null && !allFit) || blocked;
  const embedded = useToolAction('fit', operation.busy || cannotRun, () => void run(true));
  const base = { printerId, marginMm: margin, options: { orientation, partGapMm: partGap } };
  const upright = orientation === 'fixed';
  const settingsFor = (result: FitResult) => connectorSettings(simpleChoice(kind, fit), fitAutoSize(result));
  const markers = plan?.connectors && !plan.connectors.error && withConnectors
    ? markersOf(plan.connectors, settingsFor(plan).spec.sizeMm) : null;

  const onPreviewRef = useRef(onPreview);
  onPreviewRef.current = onPreview;
  const bedOutline = printer && dimensions ? { width: printer.bedXMm!, depth: printer.bedYMm!, round: printer.bedShape === 'circle' } : undefined;
  useEffect(() => { onPreviewRef.current?.(plan && !plan.alreadyFits ? { result: plan, markers, bed: bedOutline } : null); }, [plan, markers?.length, withConnectors]);
  useEffect(() => () => onPreviewRef.current?.(null), []);
  const change = <V,>(set: (value: V) => void) => (value: V) => { set(value); setPlan(null); };

  /** Plans the fit; with connectors a second time with the size taken from the first plan's faces. */
  async function showPlan(): Promise<FitResult | null> {
    const response = await operation.run('plan_fit', base);
    if (!response) return null;
    let result = response.result;
    if (withConnectors && !result.alreadyFits && result.plans.every(p => p.plan.allFit)) {
      const { spec, count, minWallMm, minSpacingMm, rim } = settingsFor(result);
      const checked = await operation.run('plan_fit', { ...base, connectors: { spec, count, minWallMm, minSpacingMm, ...(rim && { rim }) } });
      if (!checked) return null;
      result = checked.result;
    }
    setPlan(result);
    return result;
  }

  async function run(execute: boolean) {
    if (!dimensions || !marginValid) return;
    if (!execute) { await showPlan(); return; }
    // With connectors the plan is checked first, so a plan that cannot work stops before anything is cut.
    let planned = plan;
    if (withConnectors && !planned?.connectors) planned = await showPlan();
    if (withConnectors && (!planned || planned.alreadyFits || planned.connectors?.error || !planned.plans.every(p => p.plan.allFit))) return;
    const response = await operation.run('fit_to_printer', withConnectors ? { ...base, projectParts: true } : base);
    if (!response) return;
    const result = fileResult(response);
    if (!result) { setPlan(response.result); return; }
    const parts = fitConnectorParts(response.result);
    // Only an engine that arranges plates (it answers with `plates`) knows the part gap; an older
    // one would refuse the unknown field when the connectors lay the parts out again.
    const arranges = response.result.plates !== undefined;
    const source: FitSource = { result: planned ?? response.result, printerId, marginMm: margin, upright, ...(arranges && { partGapMm: partGap }) };
    const fitted = { ...result, connectorParts: parts, placedOnBed: true, fit: source, plates: platesOf(response.result.files) };
    if (!withConnectors || !planned) { setPlan(response.result); onResult(fitted); return; }
    const connected = await operation.run('add_connectors', {
      parts: requestParts(result.sessionId, parts), pairs: facePairs(parts).map(({ capA, capB }) => ({ capA, capB })),
      ...settingsFor(planned), printerId, marginMm: margin, upright, ...(arranges && { partGapMm: partGap }),
    });
    const joined = connected && fileResult(connected);
    // A failed connector run keeps nothing: the plan said it would work, so the message counts.
    if (!joined) { void discardSplit(result.sessionId).catch(() => {}); return; }
    onResult(fitted);
    onResult({ ...joined, withConnectors: true, plates: platesOf(connected.result.parts) });
  }

  const partCount = plan ? plan.plans.reduce((sum, p) => sum + p.plan.partCount, 0) : 0;
  const faceCount = plan ? plan.plans.reduce((sum, p) => sum + p.plan.faces.length, 0) : 0;
  const reason = plan?.connectors?.error;
  const anyTilted = !!plan?.plans.some(p => p.plan.parts.some(part => part.placement?.tilted));
  return <div className="space-y-3 text-small">
    <p className="text-[var(--ink-2)]">{t('splitFitIntro')}</p>
    <OperationStatus {...operation} />
    {loadError && <div role="alert"><SplitErrorText error={loadError} /> <button className={catalogActionButton} onClick={() => setAttempt(a => a + 1)}>{t('splitterRetry')}</button></div>}
    {!printers && !loadError && <p role="status">{t('splitLoadingPrinters')}</p>}
    {printers?.length === 0 && <p role="note">{t('splitNoPrinters')}</p>}
    <fieldset disabled={operation.busy} className="border-0 p-0 m-0 min-w-0 space-y-3">
      <label htmlFor={`${id}-printer`} className="block font-semibold">{t('splitPrinter')}</label>
      <select id={`${id}-printer`} className={`${fieldClass} w-full`} value={printerId} onChange={e => change(setPrinterId)(e.target.value)}>
        {!printers?.length && <option value="">—</option>}
        {printers?.map(p => <option value={p.id} key={p.id}>{p.name}</option>)}
      </select>
      {printer && !dimensions && <p role="note">{t('splitPrinterDimensionsMissing')}</p>}
      {printer && dimensions && <p className="tabular-nums">{printer.bedShape === 'circle' ? t('splitRoundBed').replace('{0}', mm(printer.bedXMm)) : `${mm(printer.bedXMm)} × ${mm(printer.bedYMm)} mm`} · {mm(printer.bedZMm)} mm<br />{t('splitKeepOuts').replace('{0}', String(printer.keepOuts?.length ?? 0))}</p>}
      <NumberField label={t('splitFitMargin')} value={margin} onChange={change(setMargin)} min={0} max={20} unit="mm" />
      <NumberField label={t('splitFitPartGap')} value={partGap} onChange={change(setPartGap)} min={0} max={50} unit="mm" describedBy={`${id}-gap-hint`} />
      <p id={`${id}-gap-hint`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitFitPartGapHint').replace('{0}', num(Math.max(MIN_PART_GAP_MM, Number.isFinite(partGap) ? partGap : 0), 1))}</p>
      <label htmlFor={`${id}-orientation`} className="block font-semibold">{t('splitFitOrientation')}</label>
      <select id={`${id}-orientation`} className={`${fieldClass} w-full`} value={orientation} onChange={e => change(setOrientation)(e.target.value as 'free' | 'fixed')}>
        <option value="free">{t('splitFitFree')}</option><option value="fixed">{t('splitFitUpright')}</option>
      </select>
      <div className="space-y-2">
        <label className="flex items-start gap-2 font-semibold"><input type="checkbox" className="mt-0.5" checked={withConnectors} aria-describedby={`${id}-conn-hint`} onChange={e => change(setWithConnectors)(e.target.checked)} />{t('splitFitConnectors')}</label>
        <p id={`${id}-conn-hint`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitFitConnectorsHint')}</p>
        {withConnectors && <div className="space-y-2 pl-6">
          <fieldset className="border-0 p-0 m-0 min-w-0">
            <legend className="mb-1">{t('splitConnKind')}</legend>
            <div className="flex flex-wrap gap-2">
              {KINDS.map(k => <label key={k.id} className={`${tile} flex-1 min-w-[6.5rem] items-center`} title={t(k.hint)}>
                <input type="radio" className="sr-only" name={`${id}-kind`} checked={kind === k.id} onChange={() => change(setKind)(k.id)} aria-labelledby={`${id}-${k.id}-name`} aria-describedby={`${id}-${k.id}`} />
                <Icon name={k.icon} size={32} strokeWidth={1.5} className="text-[var(--ink)]" />
                <span id={`${id}-${k.id}-name`} className="font-semibold">{t(k.label)}</span>
                <span id={`${id}-${k.id}`} className="sr-only">{t(k.hint)}</span>
              </label>)}
            </div>
          </fieldset>
          <fieldset className="border-0 p-0 m-0 min-w-0">
            <legend className="mb-1">{t('splitConnFit')}</legend>
            <div className="flex flex-wrap gap-2">
              {FITS.map(f => <label key={f.id} className={`${tile} flex-1 min-w-[5.5rem] flex-col !gap-0`}>
                <input type="radio" className="sr-only" name={`${id}-fit`} checked={fit === f.id} onChange={() => change(setFit)(f.id)} aria-labelledby={`${id}-${f.id}-name`} aria-describedby={`${id}-${f.id}`} />
                <span id={`${id}-${f.id}-name`} className="font-semibold">{t(f.label)}</span>
                <span id={`${id}-${f.id}`} className="text-caption text-[var(--ink-2)] tabular-nums">{t('splitConnFitGap').replace('{0}', num(FIT_CLEARANCE_MM[f.id], 1))}</span>
              </label>)}
            </div>
          </fieldset>
          <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitFitConnectorsSize')}</p>
        </div>}
      </div>
      <div className="flex flex-wrap gap-2"><button className={catalogActionButton} disabled={!dimensions || !marginValid} onClick={() => void run(false)}>{t('splitShowPlan')}</button>
        {!embedded && <button className={catalogActionButton} disabled={cannotRun} onClick={() => void run(true)}>{t('splitRun')}</button>}</div>
    </fieldset>
    {plan && <section ref={planRef} aria-label={t('splitShowPlan')} className="space-y-2" aria-live="polite">
      {plan.alreadyFits ? <p>{t('splitAlreadyFits')}</p> : <>
        <p className="font-semibold" role="status">{withConnectors && plan.connectors && !reason
          ? (kind === 'rim'
            ? t('splitFitPlanSummaryRim').replace('{0}', String(partCount)).replace('{1}', String(faceCount))
            : t('splitFitPlanSummary').replace('{0}', String(partCount)).replace('{1}', String(markers?.length ?? 0)))
          : t('splitPlanParts').replace('{0}', String(partCount))}</p>
        <p>{t(allFit ? 'splitAllFit' : 'splitNotAllFit')}{allFit && plan.plates ? <> · {t('splitFitPlates').replace('{0}', String(plan.plates))}</> : null}</p>
        {anyTilted && <p role="note" className="m-0 px-2 py-1 rounded-[3px] bg-[var(--warn-soft)] text-[var(--ink)]">{t('splitFitTiltedNote')}</p>}
        {withConnectors && reason && <p role="alert" className="m-0 text-[var(--crit)] break-words">{t('splitFitConnectorsBlocked')} {t(connectorReasonKey(reason) as TextKey)}
          {plan.connectors?.errorPart !== undefined && <> {t('splitFitConnectorsPart').replace('{0}', String(plan.connectors.errorPart + 1))}</>}</p>}
      </>}
      {plan.plans.map(p => <div key={p.objectId}><h3 className="font-semibold">{t('splitObject').replace('{0}', String(p.objectId))}</h3>
        <ul className="list-none p-0">{p.plan.parts.map(part => <li key={part.index}>{t('splitSimplePart').replace('{0}', String(part.index + 1))} · {t(part.fits ? 'splitFits' : 'splitDoesNotFit')}
          {part.placement && (plan.plates ?? 1) > 1 && <> · {t('splitPlateLabel').replace('{0}', String((part.placement.plate ?? 0) + 1))}</>}
          {part.placement?.tilted && <> · <strong>{t('splitFitTilted')}</strong></>}</li>)}</ul>
        <ul className="list-none p-0">{p.plan.faces.map(face => <li key={face.number}>{[...new Set(face.labels.map(l => l.label))].join(' ↔ ')} · {num(face.areaMm2)} mm²</li>)}</ul>
      </div>)}
    </section>}
  </div>;
}
