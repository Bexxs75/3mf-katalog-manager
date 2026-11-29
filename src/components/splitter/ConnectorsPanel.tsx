import { useEffect, useId, useMemo, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import type { ConnectorSourcePart, SplitOutput } from '../../lib/api/splitter';
import { catalogActionButton } from '../CatalogActionDialog';
import { fieldClass, NumberField } from './ToolFields';
import { useNumberFormat } from './useFormat';
import { useToolAction } from './ToolAction';
import { fileResult, OperationStatus, useSplitOperation, type ToolProps } from './useSplitOperation';

export function ConnectorsPanel({ fileId, onResult, onBusy, source, chosen, onPlane }: ToolProps & {
  source: SplitOutput | null; chosen: Set<number>; onPlane: () => void;
}) {
  const t = useT();
  const num = useNumberFormat();
  const id = useId();
  const operation = useSplitOperation(fileId, onBusy);
  const parts = useMemo(() => !source ? [] : 'files' in source
    ? source.connectorParts.length ? source.connectorParts : source.files.map(file => ({ file, partId: null, caps: [] } as ConnectorSourcePart))
    : source.parts.map(p => ({ file: p.file ?? '', partId: p.partId ?? null, objectId: p.objectId, caps: p.caps ?? [] })), [source]);
  const selected = parts.map((_, i) => i).filter(i => source && 'files' in source ? chosen.has(source.files.indexOf(parts[i].file)) : chosen.has(i));
  const [aIndex, setA] = useState(selected[0] ?? 0);
  const [bIndex, setB] = useState(selected[1] ?? 1);
  const [joint, setJoint] = useState<'pegs' | 'rim' | 'both'>('pegs');
  const [rimWidth, setRimWidth] = useState(1.6);
  const [rimHeight, setRimHeight] = useState(2);
  const [rimEdge, setRimEdge] = useState(1.5);
  const [rimClearance, setRimClearance] = useState(0.2);
  const [rimAxial, setRimAxial] = useState(0.2);
  const [shape, setShape] = useState<'triangular_prism' | 'cylinder' | 'cuboid'>('cylinder');
  const [peg, setPeg] = useState<'partial' | 'body'>('partial');
  const [size, setSize] = useState(5);
  const [length, setLength] = useState(5);
  const [clearance, setClearance] = useState(0.2);
  const [axialClearance, setAxialClearance] = useState(0.2);
  const [excluded, setExcluded] = useState<Set<string>>(new Set());
  useEffect(() => { setA(selected[0] ?? 0); setB(selected[1] ?? 1); setExcluded(new Set()); }, [source]);
  const [auto, setAuto] = useState(true);
  const [count, setCount] = useState(2);
  const [area, setArea] = useState(4);
  const [wall, setWall] = useState(1.2);
  const [spacing, setSpacing] = useState(2);
  const a = parts[aIndex], b = parts[bIndex];
  const availablePairs = a?.caps.flatMap(cap => cap.pair?.partId === b?.partId && b.caps.some(other => other.capId === cap.pair?.capId)
    ? [{ capA: cap.capId, capB: cap.pair.capId, areaMm2: cap.areaMm2 }] : []) ?? [];
  const pairs = availablePairs.filter(pair => !excluded.has(pair.capA)).map(({ capA, capB }) => ({ capA, capB }));
  const partName = (part: ConnectorSourcePart | undefined) => t('splitSimplePart').replace('{0}', String(source && 'files' in source ? source.files.indexOf(part?.file ?? '') + 1 : parts.indexOf(part!) + 1));
  const heights = [a, b].flatMap(part => {
    if (!source || !part) return [];
    if ('files' in source) return source.fileInfo?.filter(info => info.file === part.file).map(info => info.sizeMm[2]) ?? [];
    return source.parts.filter(p => p.file === part.file).map(p => p.bboxMax[2] - p.bboxMin[2]);
  });
  const sizeWarning = availablePairs.some(pair => !excluded.has(pair.capA) && size > Math.sqrt(pair.areaMm2) / 2);
  const lengthWarning = heights.some(height => length > height / 2);
  const ready = !!(a?.file && b?.file && a.partId && b.partId && a.partId !== b.partId && pairs.length);
  async function run() {
    if (!ready || !source || !a.partId || !b.partId) return;
    const input = (part: ConnectorSourcePart, partId: string) => ({ input: `session:${source.sessionId}/${part.file}`, partId, objectId: part.objectId, caps: part.caps.map(cap => { const { label: _label, ...plain } = cap as typeof cap & { label?: string }; return plain; }) });
    const response = await operation.run('add_connectors', {
      parts: [input(a, a.partId), input(b, b.partId)], pairs,
      spec: { shape: joint === 'rim' ? 'none' : shape, peg, sizeMm: size, lengthMm: length, clearanceMm: clearance, axialClearanceMm: axialClearance },
      count: auto ? { kind: 'area', cm2: area } : { kind: 'fixed', count }, minWallMm: wall, minSpacingMm: spacing,
      ...(joint !== 'pegs' && { rim: { widthMm: rimWidth, heightMm: rimHeight, edgeDistanceMm: rimEdge, clearanceMm: rimClearance, axialClearanceMm: rimAxial } }),
    });
    if (response) { const result = fileResult(response); if (result) onResult({ ...result, withConnectors: true }); }
  }
  const embedded = useToolAction('connectors', operation.busy || !ready, () => void run());
  if (!source) return <div className="space-y-3 text-small"><p>{t('splitFirstCut')}</p><button className={catalogActionButton} onClick={onPlane}>{t('splitToolPlane')}</button></div>;
  if ('files' in source && source.placedOnBed) return <div className="space-y-3 text-small"><p role="note">{t('splitConnAfterFit')}</p><button className={catalogActionButton} onClick={onPlane}>{t('splitToolPlane')}</button></div>;
  return <div className="space-y-3 text-small">
    <p className="text-[var(--ink-2)]">{t('splitConnIntro')}</p>
    <p>{t('splitConnResultScope')}</p>
    <OperationStatus {...operation} />
    <form onSubmit={e => { e.preventDefault(); void run(); }}>
      <fieldset disabled={operation.busy} className="border-0 p-0 m-0 min-w-0 space-y-3">
        {(['a', 'b'] as const).map(side => <label key={side} className="block">{t(side === 'a' ? 'splitPartA' : 'splitPartB')}
          <select className={`${fieldClass} w-full mt-1`} value={side === 'a' ? aIndex : bIndex} onChange={e => { (side === 'a' ? setA : setB)(Number(e.target.value)); setExcluded(new Set()); }}>
            {parts.map((part, index) => <option key={index} value={index}>{partName(part)}{part.file ? ` · ${part.file}` : ''}</option>)}
          </select>
        </label>)}
        {availablePairs.length ? <ul className="list-none p-0 space-y-2">{availablePairs.map((pair, index) => <li key={pair.capA}>
          <label className="flex items-start gap-2"><input type="checkbox" checked={!excluded.has(pair.capA)} onChange={e => setExcluded(previous => {
            const next = new Set(previous); if (e.target.checked) next.delete(pair.capA); else next.add(pair.capA); return next;
          })} /><span>{t('splitCutFace').replace('{0}', String(index + 1))} · {num(pair.areaMm2 / 100, 1)} cm² · {partName(a)} ↔ {partName(b)}</span></label>
        </li>)}</ul> : <p role="note">{t('splitCapsMissing')}</p>}
        <label className="block">{t('splitJoint')}<select className={`${fieldClass} w-full mt-1`} value={joint} onChange={e => setJoint(e.target.value as typeof joint)}>
          <option value="pegs">{t('splitJointPegs')}</option><option value="rim">{t('splitJointRim')}</option><option value="both">{t('splitJointBoth')}</option>
        </select></label>
        {joint !== 'pegs' && <div className="space-y-3">
          <p role="note" className="text-[var(--ink-2)]">{t('splitRimNote')}</p>
          <NumberField label={t('splitRimWidth')} value={rimWidth} onChange={setRimWidth} min={0.4} max={30} unit="mm" />
          <NumberField label={t('splitRimHeight')} value={rimHeight} onChange={setRimHeight} min={0.4} max={30} unit="mm" />
          <NumberField label={t('splitRimEdge')} value={rimEdge} onChange={setRimEdge} min={0} max={60} unit="mm" />
          <NumberField label={t('splitRimClearance')} value={rimClearance} onChange={setRimClearance} min={0} max={1} step={0.05} unit="mm" />
          <NumberField label={t('splitRimAxialClearance')} value={rimAxial} onChange={setRimAxial} min={0} max={1} step={0.05} unit="mm" />
        </div>}
        {joint !== 'rim' && <div className="space-y-3">
        {sizeWarning && <p role="note">{t('splitConnSizeWarning')}</p>}
        {lengthWarning && <p role="note">{t('splitConnLengthWarning')}</p>}
        <label className="block">{t('splitConnShape')}<select className={`${fieldClass} w-full mt-1`} value={shape} onChange={e => setShape(e.target.value as typeof shape)}>
          <option value="triangular_prism">{t('splitConnTriangle')}</option><option value="cylinder">{t('splitConnCylinder')}</option><option value="cuboid">{t('splitConnCuboid')}</option>
        </select></label>
        <label className="block">{t('splitConnPeg')}<select className={`${fieldClass} w-full mt-1`} value={peg} onChange={e => setPeg(e.target.value as typeof peg)}>
          <option value="partial">{t('splitConnPegPartial')}</option><option value="body">{t('splitConnPegBody')}</option>
        </select></label>
        <NumberField label={t('splitConnSize')} value={size} onChange={setSize} min={2} max={60} unit="mm" />
        <NumberField label={t('splitConnLength')} value={length} onChange={setLength} min={1.5} max={60} unit="mm" />
        <NumberField label={t('splitConnClearance')} value={clearance} onChange={setClearance} min={0} max={1} step={0.05} unit="mm" />
        <NumberField label={t('splitConnAxialClearance')} value={axialClearance} onChange={setAxialClearance} min={0} max={1} step={0.05} unit="mm" />
        <fieldset className="border-0 p-0 m-0"><legend>{t('splitConnCount')}</legend>
          <label className="flex gap-2"><input type="radio" name={`${id}-count`} checked={auto} onChange={() => setAuto(true)} />{t('splitConnAuto')}</label>
          <label className="flex gap-2"><input type="radio" name={`${id}-count`} checked={!auto} onChange={() => setAuto(false)} />{t('splitConnFixed')}</label>
        </fieldset>
        {auto ? <NumberField label={t('splitConnAreaPer')} value={area} onChange={setArea} min={0.1} unit="cm²" /> : <NumberField label={t('splitConnCount')} value={count} onChange={setCount} min={1} max={64} step={1} />}
        <NumberField label={t('splitConnMinWall')} value={wall} onChange={setWall} min={0} unit="mm" />
        <NumberField label={t('splitConnSpacing')} value={spacing} onChange={setSpacing} min={0} unit="mm" />
        </div>}
        {!embedded && <button className={catalogActionButton} type="submit" disabled={!ready}>{t('splitSetConnectors')}</button>}
      </fieldset>
    </form>
  </div>;
}
