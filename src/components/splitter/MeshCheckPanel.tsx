import { useEffect, useRef, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import type { CheckMeshResult } from '../../lib/api/splitter';
import { catalogActionButton } from '../CatalogActionDialog';
import { meshVerdict } from '../../lib/splitMeshVerdict';
import { useNumberFormat } from './useFormat';
import { isValidDecimal } from './DecimalField';
import { Advanced, NumberField } from './ToolFields';
import { useToolAction } from './ToolAction';
import { fileResult, OperationStatus, useSplitOperation, type ToolProps } from './useSplitOperation';

const volumeLimits = { min: 0.1, step: 0.1 };
const percentLimits = { min: 1, max: 100, step: 1 };
const dotClass = { green: 'bg-green-600', yellow: 'bg-amber-500', red: 'bg-red-600' } as const;
const verdictKey = { green: 'splitCheckGreen', yellow: 'splitCheckYellow', red: 'splitCheckRed' } as const;

/** `runSignal` counts up when another part of the splitter (a failed cut) asks for a check. */
export function MeshCheckPanel({ fileId, onResult, onBusy, disabled, runSignal = 0 }: ToolProps & { disabled: boolean; runSignal?: number }) {
  const t = useT();
  const num = useNumberFormat();
  const root = useRef<HTMLElement>(null);
  const operation = useSplitOperation(fileId, onBusy);
  const [report, setReport] = useState<CheckMeshResult | null>(null);
  const [fill, setFill] = useState(true);
  const [remove, setRemove] = useState(false);
  const [minVolume, setMinVolume] = useState(1);
  const [percent, setPercent] = useState(50);
  async function check() {
    const response = await operation.run('check_mesh', {});
    if (response) setReport(response.result);
  }
  const seenSignal = useRef(runSignal);
  useEffect(() => {
    if (runSignal === seenSignal.current) return;
    seenSignal.current = runSignal;
    root.current?.scrollIntoView?.({ block: 'nearest' });
    void check();
  }, [runSignal]);
  // In the splitter the main button runs the check; on its own the panel keeps its button.
  const embedded = useToolAction('check', disabled || operation.busy, () => void check());
  const verdict = report ? meshVerdict(report) : null;
  const repairValid = !remove || isValidDecimal(minVolume, volumeLimits);
  const simplifyValid = isValidDecimal(percent, percentLimits);
  useEffect(() => {
    const details = root.current?.querySelector('details');
    if ((!repairValid || !simplifyValid) && details) details.open = true;
  }, [repairValid, simplifyValid, report]);
  async function edit(simplify: boolean) {
    if (simplify ? !simplifyValid : !repairValid) return;
    const response = simplify ? await operation.run('simplify_mesh', { keepPercent: percent })
      : await operation.run('repair_mesh', { holeFill: fill ? 'all' : 'none', minPartVolume: remove ? minVolume : null });
    if (response) { const result = fileResult(response); if (result) { setReport(null); onResult(result); } }
  }
  return <section ref={root} className="space-y-3 text-small" aria-label={t('splitCheckModel')}>
    <p className="m-0 text-[var(--ink-2)]">{t('splitTaskCheckHint')}</p>
    {!embedded && <button className={catalogActionButton} disabled={disabled || operation.busy} onClick={() => void check()}>{t('splitCheckModel')}</button>}
    <OperationStatus {...operation} />
    {report && <div className="space-y-3 rounded-[3px] border border-[var(--line)] p-3">
      <p className="text-[var(--ink-2)]">{t('splitCheckOriginal')}</p>
      {!report.objects.length && <p>{t('splitCheckEmpty')}</p>}
      {verdict && <div className="space-y-2" role="status">
        <p className="flex gap-2 items-start font-semibold"><span aria-hidden="true" className={`mt-1 w-3 h-3 shrink-0 rounded-full border border-current ${dotClass[verdict.level]}`} />
          <span>{t(verdict.unclean ? 'splitCheckUnclean' : verdictKey[verdict.level]).replace('{0}', num(verdict.holes)).replace('{1}', num(verdict.openEdges))}</span></p>
        {verdict.level !== 'green' && <button type="button" className={catalogActionButton} disabled={disabled || operation.busy || !repairValid} onClick={() => void edit(false)}>{t('splitRepairContinue')}</button>}
      </div>}
      <Advanced label={t('splitCheckDetails')}>
      {report.objects.map(({ objectId, report: r }) => <section key={objectId} aria-label={t('splitObject').replace('{0}', String(objectId))}>
        <h3 className="font-semibold">{t('splitObject').replace('{0}', String(objectId))}</h3>
        <dl className="grid grid-cols-[1fr_auto] gap-x-3 gap-y-1">
          <dt>{t('splitHoles')}</dt><dd>{r.holes.length}</dd><dt>{t('splitOpenEdges')}</dt><dd>{r.open_edges.count}</dd>
          <dt>{t('splitLooseParts')}</dt><dd>{Math.max(0, (r.partCount ?? r.parts.length) - 1)}</dd><dt>{t('splitIntersections')}</dt><dd>{r.self_intersections?.count ?? t('splitNotChecked')}</dd>
          <dt>{t('splitWatertight')}</dt><dd>{t(r.watertight ? 'splitYes' : 'splitNo')}</dd>
        </dl>
      </section>)}
      <form onSubmit={e => { e.preventDefault(); void edit(false); }}>
        <fieldset disabled={disabled || operation.busy || !report.objects.length} className="border-0 p-0 m-0 space-y-2">
          <label className="flex gap-2"><input type="checkbox" checked={fill} onChange={e => setFill(e.target.checked)} />{t('splitFillHoles')}</label>
          <label className="flex gap-2"><input type="checkbox" checked={remove} onChange={e => setRemove(e.target.checked)} />{t('splitRemoveSmall')}</label>
          {remove && <NumberField label={t('splitMinVolume')} value={minVolume} onChange={setMinVolume} {...volumeLimits} unit="mm³" />}
          <button type="submit" disabled={!repairValid} className={catalogActionButton}>{t('splitRepair')}</button>
        </fieldset>
      </form>
      <form onSubmit={e => { e.preventDefault(); void edit(true); }}>
        <fieldset disabled={disabled || operation.busy || !report.objects.length} className="border-0 p-0 m-0 space-y-2">
          <NumberField label={t('splitKeepTriangles')} value={percent} onChange={setPercent} {...percentLimits} unit="%" />
          <button type="submit" disabled={!simplifyValid} className={catalogActionButton}>{t('splitSimplify')}</button>
        </fieldset>
      </form>
      </Advanced>
    </div>}
  </section>;
}
