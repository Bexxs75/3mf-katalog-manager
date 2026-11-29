import { useEffect, useId, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import type { AnalyzeColorsResult } from '../../lib/api/splitter';
import type { GeometryColor } from '../../lib/parseModelGeometry';
import { catalogActionButton } from '../CatalogActionDialog';
import { fieldClass, NumberField } from './ToolFields';
import { useNumberFormat } from './useFormat';
import { useToolAction } from './ToolAction';
import { fileResult, OperationStatus, useSplitOperation, type TextKey, type ToolProps } from './useSplitOperation';

const reasons: Record<string, TextKey> = {
  single_color: 'splitNoPaint', not_closed: 'splitReasonOpen', many_islands: 'splitReasonMany',
  small_islands: 'splitReasonSmall', detail_area: 'splitReasonDetail', long_borders: 'splitReasonLong',
  jagged_borders: 'splitReasonJagged', crumbs_merged: 'splitReasonCrumbs',
};

/**
 * `selection` ('all' or a filament number) and `onHover` let the preview share the choice; without them the
 * panel keeps the selection itself.
 */
export function ColorSplitPanel({ fileId, onResult, onBusy, palette, selection: shared, onSelection, onHover }: ToolProps & {
  palette: GeometryColor[]; selection?: string; onSelection?: (selection: string) => void; onHover?: (filament: number | null) => void;
}) {
  const t = useT();
  const num = useNumberFormat();
  const id = useId();
  const operation = useSplitOperation(fileId, onBusy);
  const [analysis, setAnalysis] = useState<AnalyzeColorsResult | null>(null);
  const [own, setOwn] = useState('all');
  const selection = shared ?? own;
  const setSelection = (value: string) => { setOwn(value); onSelection?.(value); };
  const [depth, setDepth] = useState(0.8);
  const [merge, setMerge] = useState(true);
  const [strength, setStrength] = useState(0.5);
  async function analyze() {
    const response = await operation.run('analyze_colors', {});
    if (response) setAnalysis(response.result);
  }
  useEffect(() => { void analyze(); }, [fileId]); // A fresh analysis whenever this tool opens.
  const filaments = [...new Set(analysis?.objects.flatMap(o => o.filaments?.length ? o.filaments.map(f => f.filament) : o.islands.map(i => i.filament)) ?? [])];
  const painted = !!analysis?.objects.some(o => new Set(o.filaments?.length ? o.filaments.map(f => f.filament) : o.islands.map(i => i.filament)).size > 1);
  async function split() {
    const response = await operation.run('color_split', { selection: selection === 'all' ? { kind: 'all' } : { kind: 'color', filament: Number(selection) }, method: 'patch', inlayDepthMm: depth, mergeInverted: merge });
    if (response) { const result = fileResult(response); if (result) onResult(result); }
  }
  const embedded = useToolAction('color', operation.busy || !painted, () => void split());
  async function smooth() {
    const response = await operation.run('smooth_paint', { strength });
    if (response) { const result = fileResult(response); if (result) onResult(result); }
  }
  return <div className="space-y-3">
    <p className="text-small text-[var(--ink-2)]">{t('splitColorIntro')}</p>
    <OperationStatus {...operation} />
    {!analysis && !operation.busy && <button className={catalogActionButton} onClick={() => void analyze()}>{t('splitterRetry')}</button>}
    {analysis && !painted && <p role="note" className="text-small">{t('splitNoPaint')}</p>}
    {analysis?.objects.map(object => {
      const totals = object.filaments?.length ? object.filaments : [...new Set(object.islands.map(i => i.filament))].map(filament => { const own = object.islands.filter(i => i.filament === filament); return { filament, islands: own.length, areaMm2: own.reduce((sum, i) => sum + i.areaMm2, 0) }; });
      const rating = object.rating === 'green' ? 'splitRatingGreen' : object.rating === 'yellow' ? 'splitRatingYellow' : object.rating === 'red' ? 'splitRatingRed' : 'splitRatingUnknown';
      return <section key={object.objectId} className="space-y-2 text-small" aria-label={t('splitObject').replace('{0}', String(object.objectId))}>
        <h3 className="font-semibold">{t('splitObject').replace('{0}', String(object.objectId))}</h3>
        <p className="flex gap-2 items-center"><span aria-hidden="true" className={`w-3 h-3 shrink-0 rounded-full border border-current ${object.rating === 'green' ? 'bg-green-600' : object.rating === 'yellow' ? 'bg-amber-500' : object.rating === 'red' ? 'bg-red-600' : 'bg-[var(--ink-3)]'}`} />{t(rating)}</p>
        <ul className="list-none p-0 space-y-1">{object.reasons.map(reason => <li key={reason}>{t(reasons[reason] ?? 'splitRatingUnknown')}</li>)}</ul>
        <ul className="list-none p-0 space-y-1">{totals.map(({ filament, islands, areaMm2 }) => {
          const color = palette.find(c => c.filament === filament);
          const chosen = selection === String(filament);
          // The row picks this colour for splitting (again: all colours); hovering it lights the area up in the preview.
          return <li key={filament}>
            <button type="button" aria-pressed={chosen} title={t('splitColorPickHint')}
              onClick={() => setSelection(chosen ? 'all' : String(filament))}
              onMouseEnter={() => onHover?.(filament)} onMouseLeave={() => onHover?.(null)} onFocus={() => onHover?.(filament)} onBlur={() => onHover?.(null)}
              className={`w-full flex gap-2 items-center text-left p-1 rounded-[3px] border bg-transparent text-[var(--ink)] cursor-pointer hover:border-[var(--accent)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${chosen ? 'border-[var(--accent)] bg-[var(--panel-2)]' : 'border-transparent'}`}>
              <span aria-hidden="true" className="w-5 h-5 shrink-0 rounded-sm border border-[var(--line-strong)]" style={{ backgroundColor: color?.color ?? 'var(--panel-2)' }} />
              <span>{t('splitFilament').replace('{0}', String(filament))}{color ? ` · ${color.name}` : ` · ${t('splitColorUnknown')}`}<span className="block text-caption tabular-nums">{num(areaMm2, 1)} mm² · {t('splitIslands').replace('{0}', String(islands))}</span></span>
            </button>
          </li>;
        })}</ul>
        {object.savings && <p className="text-caption tabular-nums">{t('splitSavings').replace('{0}', String(object.savings.before.changes - object.savings.after.changes)).replace('{1}', num(object.savings.savedTimeSeconds / 60, 1, true)).replace('{2}', num(object.savings.savedFilamentGrams, 1, true)).replace('{3}', String(object.savings.plates))}</p>}
      </section>;
    })}
    <form onSubmit={e => { e.preventDefault(); if (painted) void split(); }}>
      <fieldset disabled={operation.busy} className="m-0 p-0 border-0 min-w-0 space-y-3">
        <label className="block text-small" htmlFor={`${id}-selection`}>{t('splitColorSelection')}</label>
        <select id={`${id}-selection`} className={`${fieldClass} w-full`} value={selection} onChange={e => setSelection(e.target.value)}>
          <option value="all">{t('splitAllColors')}</option>{filaments.map(f => <option key={f} value={f}>{t('splitFilament').replace('{0}', String(f))}</option>)}
        </select>
        <fieldset className="border-0 p-0 m-0 space-y-1 text-small"><legend className="font-semibold">{t('splitColorMethod')}</legend>
          <label className="flex gap-2"><input type="radio" name={`${id}-method`} checked readOnly />{t('splitColorMethodPatch')}</label>
          <label className="flex gap-2 text-[var(--ink-2)]"><input type="radio" name={`${id}-method`} disabled />{t('splitColorMethodInterlock')}</label>
        </fieldset>
        <NumberField label={t('splitInlayDepth')} value={depth} onChange={setDepth} min={0.2} max={3} unit="mm" />
        <label className="flex gap-2 text-small"><input type="checkbox" checked={merge} onChange={e => setMerge(e.target.checked)} />{t('splitMergeInverted')}</label>
        <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitColorOptionsHint')}</p>
        {!embedded && <button className={catalogActionButton} type="submit" disabled={!painted}>{t('splitRun')}</button>}
      </fieldset>
    </form>
    <fieldset disabled={operation.busy || !painted} className="border-0 p-0 m-0 space-y-2">
      <legend className="font-semibold text-small">{t('splitSmooth')}</legend>
      <label htmlFor={`${id}-strength`} className="text-small">{t('splitStrength')} · {Math.round(strength * 100)} %</label>
      <input id={`${id}-strength`} className="w-full accent-[var(--accent)]" type="range" min={0} max={1} step={0.05} value={strength} onChange={e => setStrength(Number(e.target.value))} />
      <button type="button" className={catalogActionButton} onClick={() => void smooth()}>{t('splitSmooth')}</button>
    </fieldset>
  </div>;
}
