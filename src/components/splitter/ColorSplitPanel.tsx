import { useEffect, useId, useRef, useState } from 'react';
import { formatLayerHeightMm, formatNozzleMm } from '../../i18n/format';
import { useFormatCount, useLanguage, useT } from '../../i18n/LanguageContext';
import type { AnalyzeColorsResult, ConnectorSourcePart, FileSplitResult, PartDetail, SplitOpArgs, SplitOpResponse, SplitOpResults } from '../../lib/api/splitter';
import { colorNameKey } from '../../lib/colorNames';
import type { GeometryColor } from '../../lib/parseModelGeometry';
import { catalogActionButton } from '../CatalogActionDialog';
import { fieldClass, NumberField } from './ToolFields';
import { useNumberFormat } from './useFormat';
import { useToolAction } from './ToolAction';
import { fileResult, OperationStatus, useSplitOperation, type TextKey, type ToolProps } from './useSplitOperation';

const objectFilaments = (object: AnalyzeColorsResult['objects'][number]) =>
  object.filaments?.length ? object.filaments.map(f => f.filament) : object.islands.map(i => i.filament);
const isPainted = (result: AnalyzeColorsResult | null | undefined): result is AnalyzeColorsResult =>
  !!result?.objects.some(object => new Set(objectFilaments(object)).size > 1);

// What the engine reports about a finished split, in the user's words; unknown codes are not shown.
const warningTexts: Record<string, TextKey> = {
  ribs_skipped: 'splitWarnRibsSkipped',
  glue_recommended: 'splitWarnGlueRecommended',
  pegs_skipped: 'splitWarnPegsSkipped',
  rebate_skipped: 'splitWarnRebateSkipped', access_unchecked: 'splitWarnAccessUnchecked',
  rebate_clearance_reduced: 'splitWarnRebateClearanceReduced',
  clearance_skipped: 'splitWarnClearanceSkipped',
  mixed_parts: 'splitWarnMixed', unsplit_component: 'splitWarnMixed', flat_parts_dropped: 'splitWarnFlatDropped',
  empty_shells_dropped: 'splitWarnEmptyDropped', inlay_refused: 'splitWarnInlayRefused',
  small_parts_merged: 'splitWarnSmallMerged', thin_parts: 'splitWarnThinParts', base_in_pieces: 'splitWarnBaseInPieces', small_islands_merged: 'splitWarnIslandsMerged',
};

/** Density the weights of the parts are estimated with (PLA), g/cm³. */
export const PART_DENSITY = 1.24;

/** The split's parts as the result list and the connectors tool need them: colours by file, flat cut faces. */
export function colorSplitResult(response: SplitOpResponse<SplitOpResults['color_split']>, label?: (filament: number, color?: string) => string): FileSplitResult | null {
  const result = fileResult(response);
  if (result && response.result?.pegsPlaced != null) {
    result.pegs = { placed: response.result.pegsPlaced, islandsWithout: response.result.pegsIslandsWithout ?? 0,
      ...(response.result.pegDiagnostics?.length ? { diagnostics: response.result.pegDiagnostics } : {}) };
  }
  if (result && response.result?.connectionByIsland) result.connections = response.result.connectionByIsland;
  if (result && response.result?.ribsPlaced != null) result.ribs = { placed: response.result.ribsPlaced, islandsWithout: response.result.ribsIslandsWithout ?? 0 };
  const parts = response.result?.parts ?? [];
  if (!result) return result;
  const notes = [...new Set((response.result?.warnings ?? []).map(w => warningTexts[w]).filter((k): k is TextKey => !!k))];
  if (!parts.length) return notes.length ? { ...result, notes } : result;
  const partColors = Object.fromEntries(parts.map(part => [part.file, { filament: part.filament, color: part.color, name: part.name }]));
  // Colour layers: a file holds one colour of every object; its numbers are the sums over them.
  if (parts.some(part => part.role)) {
    const partDetails: Record<string, PartDetail> = {};
    for (const part of parts) {
      const own = partDetails[part.file] ??= { role: part.role ?? 'color', volumeMm3: 0, solids: 0 };
      own.volumeMm3 += part.volumeMm3 ?? 0;
      own.solids += part.solids ?? 1;
      if (part.minThicknessMm != null) own.minThicknessMm = Math.min(own.minThicknessMm ?? Infinity, part.minThicknessMm);
      if (part.thinAreaMm2 != null) own.thinAreaMm2 = (own.thinAreaMm2 ?? 0) + part.thinAreaMm2;
      // Which object of the file is thin, and whether the model itself is that thin there or the cut made it so.
      if (part.role === 'color' && part.minThicknessMm != null) {
        (own.bodies ??= []).push({ name: part.objectName || `#${part.objectId}`, minThicknessMm: part.minThicknessMm,
          model: !!part.thinAreaMm2 && (part.modelThinAreaMm2 ?? 0) > part.thinAreaMm2 / 2 });
      }
    }
    const labels = label ? Object.fromEntries(parts.map(part => [part.file, label(part.filament, part.color)])) : undefined;
    return { ...result, connectorParts: [], partColors, partDetails, ...(labels ? { labels } : {}), ...(notes.length ? { notes } : {}) };
  }
  // A file of the parts holds one object; the connectors read it without naming the source figure's id.
  const connectorParts: ConnectorSourcePart[] = parts.some(part => part.caps?.length)
    ? parts.map(part => ({ file: part.file, partId: part.partId, objectId: null, caps: part.caps ?? [] }))
    : [];
  return { ...result, connectorParts, partColors, ...(notes.length ? { notes } : {}) };
}

const reasons: Record<string, TextKey> = {
  single_color: 'splitNoPaint', not_closed: 'splitReasonOpen', many_islands: 'splitReasonMany',
  small_islands: 'splitReasonSmall', detail_area: 'splitReasonDetail', long_borders: 'splitReasonLong',
  jagged_borders: 'splitReasonJagged', crumbs_merged: 'splitReasonCrumbs',
};

/**
 * `selection` ('all' or a filament number) and `onHover` let the preview share the choice; without them the
 * panel keeps the selection itself.
 */
/** Nozzle and layer height the project was set up with, when its print data names them. */
export interface PrintProfile { nozzleMm?: number; layerHeightMm?: number }

/**
 * Starting values of the colour layer: at least five layers deep and two nozzle widths of wall
 * (1.2 / 0.8 mm for a 0.4 mm nozzle at 0.2 mm layers), from the project when it names them.
 */
export function layerDefaults(profile?: PrintProfile): { depth: number; wall: number } {
  const round = (value: number) => Math.round(value * 10) / 10;
  const layer = profile?.layerHeightMm;
  const nozzle = profile?.nozzleMm;
  return {
    depth: layer && layer > 0 && layer <= 1 ? Math.min(20, Math.max(1.2, round(5 * layer))) : 1.2,
    wall: nozzle && nozzle > 0 && nozzle <= 2 ? Math.min(10, round(2 * nozzle)) : 0.8,
  };
}

/** From this many parts the result list gets hard to survey (the comparison file with 103 islands gave 95 parts). */
const MANY_PARTS = 30;

export function ColorSplitPanel({ fileId, onResult, onBusy, palette, selection: shared, onSelection, onHover, canInterlock = false, canParts = false, canLayer = false, canLayerClearance = false, canLayerPegs = false, canLayerRebate = false, canLayerRibs = false, input, onConnectors, printProfile }: ToolProps & {
  /** Nozzle and layer height of the project: the starting values of the colour layer follow them. */
  printProfile?: PrintProfile;
  /** The engine cuts colours out as layers with depth, one file per colour (`color_split.layer`). */
  canLayer?: boolean;
  /** Optional pocket play (`color_split.layer_clearance`); older engines get no new fields. */
  canLayerClearance?: boolean;
  /** Optional inward pins (`color_split.layer_pegs`). */
  canLayerPegs?: boolean;
  canLayerRebate?: boolean;
  canLayerRibs?: boolean;
  /** Work on a file of a result (`session:<id>/<file>`, e.g. the painting just applied) instead of the opened model. */
  input?: string;
  palette: GeometryColor[]; selection?: string; onSelection?: (selection: string) => void; onHover?: (filament: number | null) => void;
  /** The engine offers keys and sockets on the cut faces (`color_split.interlock`). */
  canInterlock?: boolean;
  /** The engine merges small islands, names filament colours and measures flat cut faces for connectors (`color_split.parts`). */
  canParts?: boolean;
  /** After a split with "connect with pins": open the connectors tool on the parts. */
  onConnectors?: () => void;
}) {
  const t = useT();
  const count = useFormatCount();
  const num = useNumberFormat();
  const savingsText = (s: NonNullable<AnalyzeColorsResult['objects'][number]['savings']>) => {
    const changes = s.before.changes - s.after.changes;
    const minutes = s.savedTimeSeconds / 60;
    const grams = s.savedFilamentGrams;
    if (Math.min(changes, minutes, grams) >= 0) {
      return t('splitSavings').replace('{0}', String(changes)).replace('{1}', num(minutes, 1, true)).replace('{2}', num(grams, 1, true)).replace('{3}', String(s.plates));
    }
    const delta = (value: number, unit: string, digits: number, less: 'splitLess' | 'splitFewer' = 'splitLess') => {
      const amount = unit.replace('{0}', num(Math.abs(value), digits, true));
      return value === 0 ? amount : t(value < 0 ? 'splitMore' : less).replace('{0}', amount);
    };
    return t('splitDifference').replace('{0}', delta(changes, t('splitDeltaChanges'), 0, 'splitFewer'))
      .replace('{1}', delta(minutes, t('splitDeltaMinutes'), 1)).replace('{2}', delta(grams, t('splitDeltaGrams'), 1)).replace('{3}', String(s.plates));
  };
  const id = useId();
  const form = useRef<HTMLFormElement>(null);
  const operation = useSplitOperation(fileId, onBusy);
  const [analysis, setAnalysis] = useState<AnalyzeColorsResult | null>(null);
  const [own, setOwn] = useState('all');
  const selection = shared ?? own;
  const setSelection = (value: string) => { setOwn(value); onSelection?.(value); };
  const [depth, setDepth] = useState(0.8);
  const [merge, setMerge] = useState(true);
  const [strength, setStrength] = useState(0.5);
  const [picked, setMethod] = useState<'layer' | 'patch' | 'interlock' | null>(null);
  // Printable colour parts are the default wherever the engine offers them.
  const method = picked ?? (canLayer ? 'layer' : 'patch');
  const layer = canLayer && method === 'layer';
  const defaults = layerDefaults(printProfile);
  const [layerDepth, setLayerDepth] = useState(defaults.depth);
  const [lateralClearance, setLateralClearance] = useState(canLayerRebate ? 0.15 : 0);
  const [depthClearance, setDepthClearance] = useState(0);
  const [pegs, setPegs] = useState(false);
  const [pegDiameter, setPegDiameter] = useState(3);
  const [pegLength, setPegLength] = useState(2);
  const [pegClearance, setPegClearance] = useState(0.15);
  const [connection, setConnection] = useState<'auto' | 'pegs' | 'rebate' | 'ribs' | 'none'>('auto');
  const [lip, setLip] = useState(0.8);
  const [rebateWidth, setRebateWidth] = useState(1.2);
  const [rebateClearance, setRebateClearance] = useState(0.1);
  const usePegs = canLayerRebate ? connection === 'auto' || connection === 'pegs' : canLayerPegs && pegs;
  const useRebate = canLayerRebate && (connection === 'auto' || connection === 'rebate');
  const validRebate = !layer || !useRebate || [[lip, 0.1, 10], [rebateWidth, 0.1, 20], [rebateClearance, 0.1, 1]]
    .every(([v, min, max]) => Number.isFinite(v) && v >= min && v <= max);
  const validPegs = !layer || !usePegs ||
    [[pegDiameter, 0.5, 20], [pegLength, 0.2, 20], [pegClearance, 0, 1]].every(([v, min, max]) => Number.isFinite(v) && v >= min && v <= max);
  const validClearance = !layer || !canLayerClearance || [lateralClearance, depthClearance].every(v => Number.isFinite(v) && v >= 0 && v <= 1);
  const [minWall, setMinWall] = useState(defaults.wall);
  const { language } = useLanguage();
  const projectValues = [
    printProfile?.nozzleMm ? `${t('printDataNozzle')} ${formatNozzleMm(printProfile.nozzleMm, language)}` : null,
    printProfile?.layerHeightMm ? `${t('printDataLayerHeight')} ${formatLayerHeightMm(printProfile.layerHeightMm, language)}` : null,
  ].filter(Boolean).join(' · ');
  const [minVolume, setMinVolume] = useState(50);
  const [byIsland, setByIsland] = useState(false);
  const [layerMerge, setLayerMerge] = useState(true);
  const [keyDepth, setKeyDepth] = useState(2);
  const [keyClearance, setKeyClearance] = useState(0.15);
  const [mergeSmall, setMergeSmall] = useState(false);
  const [mergeBelow, setMergeBelow] = useState(2);
  const [connect, setConnect] = useState(false);
  const merging = layer ? layerMerge && mergeBelow > 0 : canParts && mergeSmall && mergeBelow > 0;
  const source = input ? { input } : {};
  const colorLabel = (filament: number, color?: string) => {
    const name = colorNameKey(color ?? palette.find(c => c.filament === filament)?.color);
    return name ? t('splitColorLabelNamed').replace('{0}', String(filament)).replace('{1}', t(name)) : t('splitColorLabel').replace('{0}', String(filament));
  };
  // What counts as a tiny island: the merge limit the user set, else 2 mm² (about 1.4 × 1.4 mm).
  const smallLimit = canParts && mergeBelow > 0 ? mergeBelow : 2;
  const mergeArgs = (): { mergeBelowMm2?: number } => merging ? { mergeBelowMm2: mergeBelow } : {};
  const [analyzing, setAnalyzing] = useState(false);
  const analysisKey = JSON.stringify([fileId, input, mergeArgs()]);
  const pending = useRef<{ key: string; promise: Promise<AnalyzeColorsResult | undefined> } | null>(null);
  function analyze() {
    const previous = pending.current;
    if (previous?.key === analysisKey) return;
    setAnalyzing(true);
    const run = async () => {
      const response = await operation.run('analyze_colors', { ...mergeArgs(), ...source });
      return response?.result;
    };
    // Only one operation may run at a time. Skip superseded settings while waiting.
    const promise: Promise<AnalyzeColorsResult | undefined> = previous ? previous.promise.then(() =>
      form.current && pending.current?.promise === promise ? run() : undefined) : run();
    pending.current = { key: analysisKey, promise };
    void promise.then(result => {
      if (!form.current || pending.current?.promise !== promise) return;
      setAnalysis(result ?? null);
      setAnalyzing(false);
      pending.current = null;
    });
  }
  useEffect(analyze, [analysisKey]);
  const filaments = [...new Set(analysis?.objects.flatMap(objectFilaments) ?? [])];
  const painted = isPainted(analysis);
  const splitDisabled = (operation.busy && !analyzing) || !painted || !validClearance || !validPegs || !validRebate;
  async function split() {
    if (splitDisabled || !form.current?.reportValidity()) return;
    // Disabled controls are skipped by reportValidity during analysis.
    if (analyzing && Array.from(form.current.querySelectorAll('input')).some(field => field.validity.customError)) return;
    const fresh = pending.current ? await pending.current.promise : analysis;
    if (!form.current || pending.current || !isPainted(fresh)) return;
    if (selection !== 'all' && !fresh.objects.flatMap(objectFilaments).includes(Number(selection))) return;
    if (layer) {
      const response = await operation.run('color_split', {
        selection: selection === 'all' ? { kind: 'all' } : { kind: 'color', filament: Number(selection) },
        ...(canLayerClearance ? { lateralClearanceMm: lateralClearance, depthClearanceMm: depthClearance } : {}),
        ...(canLayerRebate ? { connection,
          ...(useRebate ? { lipMm: lip, rebateWidthMm: rebateWidth, rebateClearanceMm: rebateClearance } : {}),
          ...(usePegs ? { pegDiameterMm: pegDiameter, pegLengthMm: pegLength, pegClearanceMm: pegClearance, pegSpacingMm: 15 } : {}),
        } : canLayerPegs ? { pegs, ...(pegs ? { pegDiameterMm: pegDiameter, pegLengthMm: pegLength, pegClearanceMm: pegClearance, pegSpacingMm: 15 } : {}) } : {}),
        method: 'layer', layerDepthMm: layerDepth, minWallMm: minWall, minPartVolumeMm3: minVolume, grouping: byIsland ? 'island' : 'color', ...mergeArgs(), ...source,
      });
      const result = response && colorSplitResult(response, colorLabel);
      if (result) onResult({ ...result, minWallMm: minWall });
      return;
    }
    const interlock = canInterlock && method === 'interlock';
    const args: SplitOpArgs['color_split'] = {
      selection: selection === 'all' ? { kind: 'all' } : { kind: 'color', filament: Number(selection) },
      method: interlock ? 'interlock' : 'patch', inlayDepthMm: depth, mergeInverted: merge,
      ...(interlock ? { keyDepthMm: keyDepth, keyClearanceMm: keyClearance } : {}), ...mergeArgs(), ...source,
    };
    const response = await operation.run('color_split', args);
    if (!response) return;
    const result = colorSplitResult(response);
    if (!result) return;
    const pins = connect && canParts;
    const notes = [...(result.notes ?? []), ...(pins && !result.connectorParts.length ? ['splitConnectNone' as const] : [])];
    onResult(notes.length ? { ...result, notes } : result);
    if (pins && result.connectorParts.length) onConnectors?.();
  }
  // "Fill smoothly" and "Interlock" make one part per colour island; the engine merges a few islands, so the count is an upper bound.
  const partEstimate = analysis?.objects.reduce((sum, o) => sum + o.islandCount, 0) ?? 0;
  const embedded = useToolAction('color', splitDisabled, () => void split());
  async function smooth() {
    const response = await operation.run('smooth_paint', { strength });
    if (response) { const result = fileResult(response); if (result) onResult(result); }
  }
  return <div className="space-y-3">
    <p className="text-small text-[var(--ink-2)]">{t(input ? 'splitColorsAfterPaintHint' : 'splitColorIntro')}</p>
    <OperationStatus {...operation} />

    {!analysis && !operation.busy && <button className={catalogActionButton} onClick={() => void analyze()}>{t('splitterRetry')}</button>}
    {analysis && !painted && <p role="note" className="text-small">{t('splitNoPaint')}</p>}
    {analysis?.objects.map(object => {
      const totals = object.filaments?.length ? object.filaments : [...new Set(object.islands.map(i => i.filament))].map(filament => { const own = object.islands.filter(i => i.filament === filament); return { filament, islands: own.length, areaMm2: own.reduce((sum, i) => sum + i.areaMm2, 0) }; });
      // Tiny islands per colour, when the engine listed every island (long lists come shortened).
      const complete = object.islands.length >= object.islandCount;
      const small = (filament: number) => complete ? object.islands.filter(i => i.filament === filament && i.areaMm2 < smallLimit).length : 0;
      const rating = object.rating === 'green' ? 'splitRatingGreen' : object.rating === 'yellow' ? 'splitRatingYellow' : object.rating === 'red' ? 'splitRatingRed' : 'splitRatingUnknown';
      return <section key={object.objectId} className="space-y-2 text-small" aria-label={t('splitObject').replace('{0}', String(object.objectId))}>
        <h3 className="font-semibold">{t('splitObject').replace('{0}', String(object.objectId))}</h3>
        <p className="flex gap-2 items-center"><span aria-hidden="true" className={`w-3 h-3 shrink-0 rounded-full border border-current ${object.rating === 'green' ? 'bg-green-600' : object.rating === 'yellow' ? 'bg-amber-500' : object.rating === 'red' ? 'bg-red-600' : 'bg-[var(--ink-3)]'}`} />{t(rating)}</p>
        <ul className="list-none p-0 space-y-1">{object.reasons.map(reason => <li key={reason}>{t(reasons[reason] ?? 'splitRatingUnknown')}</li>)}</ul>
        <ul className="list-none p-0 space-y-1">{totals.map(({ filament, islands, areaMm2, ...own }) => {
          // The engine reads the colour from the project itself; the view's palette is the fallback.
          const known = palette.find(c => c.filament === filament);
          const engine = own as { color?: string; name?: string };
          const color = engine.color || known ? { color: engine.color ?? known?.color ?? '', name: engine.name ?? known?.name ?? '' } : undefined;
          const chosen = selection === String(filament);
          // The row picks this colour for splitting (again: all colours); hovering it lights the area up in the preview.
          return <li key={filament}>
            <button type="button" disabled={operation.busy} aria-pressed={chosen} title={t('splitColorPickHint')}
              onClick={() => setSelection(chosen ? 'all' : String(filament))}
              onMouseEnter={() => onHover?.(filament)} onMouseLeave={() => onHover?.(null)} onFocus={() => onHover?.(filament)} onBlur={() => onHover?.(null)}
              className={`w-full flex gap-2 items-center text-left p-1 rounded-[3px] border bg-transparent text-[var(--ink)] cursor-pointer hover:border-[var(--accent)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${chosen ? 'border-[var(--accent)] bg-[var(--panel-2)]' : 'border-transparent'}`}>
              <span aria-hidden="true" className="w-5 h-5 shrink-0 rounded-sm border border-[var(--line-strong)]" style={{ backgroundColor: color?.color || 'var(--panel-2)' }} />
              <span>{t('splitFilament').replace('{0}', String(filament))}{color ? (color.name ? ` · ${color.name}` : '') : ` · ${t('splitColorUnknown')}`}<span className="block text-caption tabular-nums">{num(areaMm2, 1)} mm² · {count(t('splitIslands'), islands)}{small(filament) > 0 && ` · ${t('splitIslandsSmall').replace('{0}', String(small(filament))).replace('{1}', num(smallLimit, 1))}`}</span></span>
            </button>
          </li>;
        })}</ul>
        {object.savings && <p className="text-caption tabular-nums">{savingsText(object.savings)}</p>}
      </section>;
    })}
    <form ref={form} className="space-y-3" onSubmit={e => { e.preventDefault(); if (painted) void split(); }}>
      <fieldset disabled={operation.busy} className="m-0 p-0 border-0 min-w-0 space-y-3">
        <label className="block text-small" htmlFor={`${id}-selection`}>{t('splitColorSelection')}</label>
        <select id={`${id}-selection`} className={`${fieldClass} w-full`} value={selection} onChange={e => setSelection(e.target.value)}>
          <option value="all">{t('splitAllColors')}</option>{filaments.map(f => <option key={f} value={f}>{t('splitFilament').replace('{0}', String(f))}</option>)}
        </select>
        <fieldset className="border-0 p-0 m-0 space-y-1 text-small"><legend className="font-semibold">{t(layer ? 'splitColorMethodLayerLegend' : method === 'interlock' && canInterlock ? 'splitColorMethodKeysLegend' : 'splitColorMethod')}</legend>
          {canLayer && <label className="flex gap-2"><input type="radio" name={`${id}-method`} checked={layer} onChange={() => setMethod('layer')} aria-describedby={`${id}-layer`} />{t('splitColorMethodLayer')}</label>}
          <label className="flex gap-2"><input type="radio" name={`${id}-method`} checked={!layer && (!canInterlock || method !== 'interlock')} onChange={() => setMethod('patch')} />{t('splitColorMethodPatch')}</label>
          <label className={`flex gap-2 ${canInterlock ? '' : 'text-[var(--ink-2)]'}`}><input type="radio" name={`${id}-method`} disabled={!canInterlock} checked={canInterlock && method === 'interlock'} onChange={() => setMethod('interlock')} />{t(canInterlock ? 'splitColorMethodKeys' : 'splitColorMethodInterlock')}</label>
        </fieldset>
        {layer && <div className="space-y-2">
          <p id={`${id}-layer`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitLayerHint')}</p>
          <NumberField label={t('splitLayerDepth')} value={layerDepth} onChange={setLayerDepth} min={0.2} max={20} step={0.1} unit="mm" describedBy={`${id}-depth`} />
          <NumberField label={t('splitLayerMinWall')} value={minWall} onChange={setMinWall} min={0} max={10} step={0.1} unit="mm" describedBy={`${id}-depth`} />
          <p id={`${id}-depth`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitLayerDepthHint')}{projectValues && ` ${t('splitLayerFromProject').replace('{values}', projectValues)}`}</p>
          {canLayerClearance && <div className="space-y-2">
            <NumberField label={t('splitLayerLateralClearance')} value={lateralClearance} onChange={setLateralClearance} min={0} max={1} step={0.05} unit="mm" describedBy={`${id}-clearance`} />
            <NumberField label={t('splitLayerDepthClearance')} value={depthClearance} onChange={setDepthClearance} min={0} max={1} step={0.05} unit="mm" describedBy={`${id}-clearance`} />
            <p id={`${id}-clearance`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitLayerClearanceHint')}</p>
          </div>}
          {canLayerRebate && <div className="space-y-2">
            <label htmlFor={`${id}-connection`} className="block text-small">{t('splitConnection')}</label>
            <select id={`${id}-connection`} className={`${fieldClass} w-full`} value={connection} onChange={e => setConnection(e.target.value as typeof connection)}>
              <option value="auto">{t('splitConnectionAuto')}</option><option value="pegs">{t('splitLayerPegs')}</option>
              {canLayerRibs && <option value="ribs">{t('splitConnectionRibs')}</option>}<option value="rebate">{t('splitConnectionRebate')}</option><option value="none">{t('splitConnectionNone')}</option>
            </select>
            {useRebate && <>
              <NumberField label={t('splitRebateLip')} value={lip} onChange={setLip} min={0.1} max={10} step={0.1} unit="mm" />
              <NumberField label={t('splitRebateWidth')} value={rebateWidth} onChange={setRebateWidth} min={0.1} max={20} step={0.1} unit="mm" />
              <NumberField label={t('splitRebateClearance')} value={rebateClearance} onChange={setRebateClearance} min={0.1} max={1} step={0.05} unit="mm" />
              <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitRebateHint')}</p>
              {connection === 'rebate' && <p role="note" className="text-caption">{t('splitWarnAccessUnchecked')}</p>}
            </>}
          </div>}
          {(canLayerPegs || canLayerRebate) && <div className="space-y-2">
            {!canLayerRebate && <label className="flex gap-2 text-small"><input type="checkbox" checked={pegs} onChange={e => setPegs(e.target.checked)} aria-describedby={`${id}-pegs`} />{t('splitLayerPegs')}</label>}
            {usePegs && <>
              <NumberField label={t('splitPegDiameter')} value={pegDiameter} onChange={setPegDiameter} min={0.5} max={20} step={0.1} unit="mm" />
              <NumberField label={t('splitPegLength')} value={pegLength} onChange={setPegLength} min={0.2} max={20} step={0.1} unit="mm" />
              <NumberField label={t('splitPegClearance')} value={pegClearance} onChange={setPegClearance} min={0} max={1} step={0.05} unit="mm" />
            </>}
            {usePegs && <p id={`${id}-pegs`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitPegsHint')}</p>}
          </div>}
          <NumberField label={t('splitLayerMinVolume')} value={minVolume} onChange={setMinVolume} min={0} max={100000} step={1} unit="mm³" describedBy={`${id}-tiny`} />
          <p id={`${id}-tiny`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitLayerMinVolumeHint')}</p>
          <label className="flex gap-2 text-small"><input type="checkbox" checked={layerMerge} onChange={e => setLayerMerge(e.target.checked)} />{t('splitLayerSmallIslands')}</label>
          <label className="flex gap-2 text-small"><input type="checkbox" checked={byIsland} onChange={e => setByIsland(e.target.checked)} />{t('splitLayerByIsland')}</label>
          <p role="note" className="m-0 px-2 py-1.5 rounded-[3px] border border-[var(--line)] bg-[var(--panel-2)] text-caption text-[var(--ink-2)]">{t('splitLayerAmsHint')}</p>
        </div>}
        {canInterlock && method === 'interlock' && <div className="space-y-2 pl-6">
          <NumberField label={t('splitKeyDepth')} value={keyDepth} onChange={setKeyDepth} min={0.4} max={20} unit="mm" describedBy={`${id}-keys`} />
          <NumberField label={t('splitKeyClearance')} value={keyClearance} onChange={setKeyClearance} min={0} max={1} step={0.05} unit="mm" describedBy={`${id}-keys`} />
          <p id={`${id}-keys`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitKeysHint')}</p>
        </div>}
        {!layer && <NumberField label={t('splitInlayDepth')} value={depth} onChange={setDepth} min={0.2} max={3} unit="mm" />}
        {!layer && <label className="flex gap-2 text-small"><input type="checkbox" checked={merge} onChange={e => setMerge(e.target.checked)} />{t('splitMergeInverted')}</label>}
        {!layer && <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitColorOptionsHint')}</p>}
        {!layer && partEstimate > 0 && <div className="space-y-1">
          <p className="m-0 text-caption tabular-nums">{t('splitIslandPartCount').replace('{0}', String(partEstimate))}</p>
          {partEstimate > MANY_PARTS && <p role="note" className="m-0 text-caption text-[var(--ink-2)]">{t('splitIslandPartCountMany')}</p>}
        </div>}
      </fieldset>
      {canParts && !layer && <div className="space-y-2">
        <label className="flex gap-2 text-small"><input type="checkbox" disabled={operation.busy} checked={mergeSmall} onChange={e => setMergeSmall(e.target.checked)} aria-describedby={`${id}-small`} />{t('splitMergeSmall')}</label>
        {mergeSmall && <div className="pl-6"><NumberField label={t('splitMergeBelow')} value={mergeBelow} commit="blur" onChange={operation.busy ? undefined : setMergeBelow} min={0.1} max={10000} step={0.1} unit="mm²" describedBy={`${id}-small`} /></div>}
        <p id={`${id}-small`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitMergeSmallHint')}</p>
        <label className="flex gap-2 text-small"><input type="checkbox" disabled={operation.busy} checked={connect} onChange={e => setConnect(e.target.checked)} aria-describedby={`${id}-pins`} />{t('splitConnectPins')}</label>
        <p id={`${id}-pins`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitConnectPinsHint')}</p>
      </div>}
      {!embedded && <button className={catalogActionButton} type="submit" disabled={splitDisabled}>{t('splitRun')}</button>}
    </form>
    {!input && <fieldset disabled={operation.busy || !painted} className="border-0 p-0 m-0 space-y-2">
      <legend className="font-semibold text-small">{t('splitSmooth')}</legend>
      <label htmlFor={`${id}-strength`} className="text-small">{t('splitStrength')} · {Math.round(strength * 100)} %</label>
      <input id={`${id}-strength`} className="w-full accent-[var(--accent)]" type="range" min={0} max={1} step={0.05} value={strength} onChange={e => setStrength(Number(e.target.value))} />
      <button type="button" className={catalogActionButton} onClick={() => void smooth()}>{t('splitSmooth')}</button>
    </fieldset>}
  </div>;
}
