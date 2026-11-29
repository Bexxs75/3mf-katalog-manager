import { useEffect, useId, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { listPrinters } from '../../lib/api/printers';
import type { FitResult } from '../../lib/api/splitter';
import type { Printer } from '../../types';
import { toAppError, type AppError } from '../../lib/errors';
import { catalogActionButton } from '../CatalogActionDialog';
import { fieldClass, NumberField } from './ToolFields';
import { useNumberFormat } from './useFormat';
import { useToolAction } from './ToolAction';
import { fileResult, OperationStatus, SplitErrorText, useSplitOperation, type ToolProps } from './useSplitOperation';

export function FitPanel({ fileId, onResult, onBusy }: ToolProps) {
  const t = useT();
  const num = useNumberFormat();
  const id = useId();
  const operation = useSplitOperation(fileId, onBusy);
  const [printers, setPrinters] = useState<Printer[] | null>(null);
  const [loadError, setLoadError] = useState<AppError | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [printerId, setPrinterId] = useState('');
  const [margin, setMargin] = useState(2);
  const [orientation, setOrientation] = useState<'free' | 'fixed'>('free');
  const [plan, setPlan] = useState<FitResult | null>(null);
  useEffect(() => {
    let current = true;
    setLoadError(null);
    listPrinters().then(rows => { if (current) { setPrinters(rows); setPrinterId(rows[0]?.id ?? ''); } }, e => { if (current) setLoadError(toAppError(e)); });
    return () => { current = false; };
  }, [attempt]);
  const printer = printers?.find(p => p.id === printerId);
  const dimensions = !!printer && [printer.bedXMm, printer.bedYMm, printer.bedZMm].every(v => v !== null && Number.isFinite(v) && v > 0);
  const marginValid = Number.isFinite(margin) && margin >= 0 && margin <= 20;
  const cannotRun = !dimensions || !marginValid || !!plan?.alreadyFits || (plan !== null && !plan.plans.every(p => p.plan.allFit));
  const embedded = useToolAction('fit', operation.busy || cannotRun, () => void run(true));
  async function run(execute: boolean) {
    if (!dimensions || !marginValid) return;
    const response = await operation.run(execute ? 'fit_to_printer' : 'plan_fit', { printerId, marginMm: margin, options: { orientation } });
    if (!response) return;
    setPlan(response.result);
    const result = fileResult(response);
    if (result) onResult({ ...result, connectorParts: [], placedOnBed: true });
  }
  return <div className="space-y-3 text-small">
    <p className="text-[var(--ink-2)]">{t('splitFitIntro')}</p>
    <OperationStatus {...operation} />
    {loadError && <div role="alert"><SplitErrorText error={loadError} /> <button className={catalogActionButton} onClick={() => setAttempt(a => a + 1)}>{t('splitterRetry')}</button></div>}
    {!printers && !loadError && <p role="status">{t('splitLoadingPrinters')}</p>}
    {printers?.length === 0 && <p role="note">{t('splitNoPrinters')}</p>}
    <fieldset disabled={operation.busy} className="border-0 p-0 m-0 min-w-0 space-y-3">
      <label htmlFor={`${id}-printer`} className="block font-semibold">{t('splitPrinter')}</label>
      <select id={`${id}-printer`} className={`${fieldClass} w-full`} value={printerId} onChange={e => { setPrinterId(e.target.value); setPlan(null); }}>
        {!printers?.length && <option value="">—</option>}
        {printers?.map(p => <option value={p.id} key={p.id}>{p.name}</option>)}
      </select>
      {printer && !dimensions && <p role="note">{t('splitPrinterDimensionsMissing')}</p>}
      {printer && dimensions && <p className="tabular-nums">{printer.bedShape === 'circle' ? t('splitRoundBed').replace('{0}', String(printer.bedXMm)) : `${printer.bedXMm} × ${printer.bedYMm} mm`} · {printer.bedZMm} mm<br />{t('splitKeepOuts').replace('{0}', String(printer.keepOuts?.length ?? 0))}</p>}
      <NumberField label={t('splitFitMargin')} value={margin} onChange={value => { setMargin(value); setPlan(null); }} min={0} max={20} unit="mm" />
      <label htmlFor={`${id}-orientation`} className="block font-semibold">{t('splitFitOrientation')}</label>
      <select id={`${id}-orientation`} className={`${fieldClass} w-full`} value={orientation} onChange={e => { setOrientation(e.target.value as 'free' | 'fixed'); setPlan(null); }}>
        <option value="free">{t('splitFitFree')}</option><option value="fixed">{t('splitFitUpright')}</option>
      </select>
      <div className="flex flex-wrap gap-2"><button className={catalogActionButton} disabled={!dimensions || !marginValid} onClick={() => void run(false)}>{t('splitShowPlan')}</button>
        {!embedded && <button className={catalogActionButton} disabled={cannotRun} onClick={() => void run(true)}>{t('splitRun')}</button>}</div>
    </fieldset>
    {plan && <section aria-label={t('splitShowPlan')} className="space-y-2" aria-live="polite">
      {plan.alreadyFits ? <p>{t('splitAlreadyFits')}</p> : <>
        <p>{t('splitPlanParts').replace('{0}', String(plan.plans.reduce((sum, p) => sum + p.plan.partCount, 0)))}</p>
        <p>{t(plan.plans.every(p => p.plan.allFit) ? 'splitAllFit' : 'splitNotAllFit')}</p>
      </>}
      {plan.plans.map(p => <div key={p.objectId}><h3 className="font-semibold">{t('splitObject').replace('{0}', String(p.objectId))}</h3>
        <ul className="list-none p-0">{p.plan.parts.map(part => <li key={part.index}>{t('splitSimplePart').replace('{0}', String(part.index + 1))} · {t(part.fits ? 'splitFits' : 'splitDoesNotFit')}</li>)}</ul>
        <ul className="list-none p-0">{p.plan.faces.map(face => <li key={face.number}>{[...new Set(face.labels.map(l => l.label))].join(' ↔ ')} · {num(face.areaMm2)} mm²</li>)}</ul>
      </div>)}
    </section>}
  </div>;
}
