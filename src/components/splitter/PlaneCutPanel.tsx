import { useId } from 'react';
import { useT } from '../../i18n/LanguageContext';
import {
  MAX_PLANES, MAX_TILT, centerOf, changeAxis, clamp, cutPlaneOf, crossesBox, defaultPlane, axisIndex, positionRange, roundMm,
  type Axis, type Box, type PlaneSpec,
} from '../../lib/splitPlanes';
import { catalogActionButton } from '../CatalogActionDialog';

export type KeepParts = 'both' | 'a' | 'b';

export interface PlaneCutSettings {
  planes: PlaneSpec[];
  selectedId: string;
  cap: boolean;
  keep: KeepParts;
  spread: number;
}

interface Props {
  box: Box;
  settings: PlaneCutSettings;
  onChange: (next: PlaneCutSettings) => void;
}

const AXES: Axis[] = ['x', 'y', 'z'];

const fieldClass = 'h-8 px-2 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] text-small tabular-nums';
const labelClass = 'block text-small font-semibold mb-1';

/** Parses a number field; an empty or broken value keeps the old one. */
function numberFrom(text: string, fallback: number) {
  const value = Number(text.replace(',', '.'));
  return Number.isFinite(value) ? value : fallback;
}

/** Settings of the "Plane cut" tool: the list of planes and the form of the selected one. */
export function PlaneCutPanel({ box, settings, onChange }: Props) {
  const t = useT();
  const id = useId();
  const { planes, selectedId } = settings;
  const selected = planes.find(p => p.id === selectedId) ?? planes[0];
  const index = planes.indexOf(selected);
  const [min, max] = positionRange(box, selected.axis);
  const missesModel = !crossesBox(cutPlaneOf(selected, box), box);

  const update = (patch: Partial<PlaneSpec>) =>
    onChange({ ...settings, planes: planes.map(p => (p.id === selected.id ? { ...p, ...patch } : p)) });
  const addPlane = () => {
    // A second plane on another axis is what people usually want (quarters).
    const used = new Set(planes.map(p => p.axis));
    const axis = AXES.find(a => !used.has(a)) ?? 'z';
    const plane = defaultPlane(box, axis);
    onChange({ ...settings, planes: [...planes, plane], selectedId: plane.id });
  };
  const removePlane = () => {
    const rest = planes.filter(p => p.id !== selected.id);
    onChange({ ...settings, planes: rest, selectedId: rest[Math.max(0, index - 1)].id });
  };
  const axisName = (axis: Axis) => t(axis === 'x' ? 'splitAxisX' : axis === 'y' ? 'splitAxisY' : 'splitAxisZ');
  const planeName = (plane: PlaneSpec, n: number) =>
    t('splitPlaneItem').replace('{0}', String(n + 1)).replace('{1}', axisName(plane.axis)).replace('{2}', String(roundMm(plane.position)));

  return (
    <div className="space-y-4">
      <p className="m-0 text-small text-[var(--ink-2)]">{planes.length > 1 ? t('splitPlaneIntroMany') : t('splitPlaneIntro')}</p>

      <fieldset className="m-0 p-0 border-0">
        <legend className={labelClass}>{t('splitPlanesLegend')}</legend>
        <ul className="m-0 p-0 list-none space-y-1" aria-label={t('splitPlanesLegend')}>
          {planes.map((plane, n) => (
            <li key={plane.id}>
              <label className={`flex items-center gap-2 px-2 py-1 rounded-[3px] border cursor-pointer text-small ${plane.id === selected.id ? 'border-[var(--accent)] bg-[var(--panel-2)]' : 'border-[var(--line)]'}`}>
                <input type="radio" name={`${id}-plane`} checked={plane.id === selected.id} onChange={() => onChange({ ...settings, selectedId: plane.id })} />
                <span className="tabular-nums">{planeName(plane, n)}</span>
              </label>
            </li>
          ))}
        </ul>
        <div className="flex flex-wrap gap-2 mt-2">
          <button type="button" className={catalogActionButton} onClick={addPlane} disabled={planes.length >= MAX_PLANES}>{t('splitPlaneAdd')}</button>
          <button type="button" className={catalogActionButton} onClick={removePlane} disabled={planes.length <= 1}>
            {t('splitPlaneRemoveLabel').replace('{0}', String(index + 1))}</button>
        </div>
      </fieldset>

      <fieldset className="m-0 p-0 border-0">
        <legend className={labelClass}>{t('splitAxis')}</legend>
        <div className="flex gap-2" role="radiogroup" aria-label={t('splitAxis')}>
          {AXES.map(axis => (
            <label key={axis} className={`flex-1 flex items-center justify-center gap-1 h-8 rounded-[3px] border cursor-pointer text-small font-semibold ${selected.axis === axis ? 'border-[var(--accent)] bg-[var(--panel-2)]' : 'border-[var(--line-strong)]'}`}>
              <input type="radio" className="sr-only" name={`${id}-axis`} checked={selected.axis === axis}
                onChange={() => onChange({ ...settings, planes: planes.map(p => (p.id === selected.id ? changeAxis(p, axis, box) : p)) })} />
              {axisName(axis)}
            </label>
          ))}
        </div>
      </fieldset>

      <div>
        <label className={labelClass} htmlFor={`${id}-position`}>{t('splitPosition')}</label>
        <div className="flex items-center gap-2">
          <input id={`${id}-position-range`} type="range" className="flex-1 min-w-0 accent-[var(--accent)]" min={min} max={max} step={0.1}
            value={clamp(selected.position, min, max)} aria-label={t('splitPositionSlider')}
            onChange={e => update({ position: roundMm(Number(e.target.value)) })} />
          <input id={`${id}-position`} type="number" inputMode="decimal" className={`${fieldClass} w-24`} step={0.1} min={min} max={max}
            value={selected.position} onChange={e => update({ position: roundMm(numberFrom(e.target.value, selected.position)) })} />
          <span className="text-small text-[var(--ink-2)]">mm</span>
        </div>
        <div className="flex flex-wrap items-center gap-2 mt-2">
          <button type="button" className={catalogActionButton} onClick={() => update({ position: roundMm(centerOf(box)[axisIndex(selected.axis)]) })}>{t('splitPositionMiddle')}</button>
          <span className="text-caption text-[var(--ink-3)] tabular-nums">{t('splitPositionRange').replace('{0}', String(min)).replace('{1}', String(max))}</span>
        </div>
        {missesModel && <p role="status" className="m-0 mt-2 text-small text-[var(--warn,var(--crit))]">{t('splitPlaneMisses')}</p>}
      </div>

      <div className="grid grid-cols-2 gap-3">
        <div>
          <label className={labelClass} htmlFor={`${id}-tilt`}>{t('splitTilt')}</label>
          <div className="flex items-center gap-2">
            <input id={`${id}-tilt`} type="number" className={`${fieldClass} w-20`} min={-MAX_TILT} max={MAX_TILT} step={1}
              value={selected.tilt} onChange={e => update({ tilt: clamp(Math.round(numberFrom(e.target.value, selected.tilt)), -MAX_TILT, MAX_TILT) })} />
            <span className="text-small text-[var(--ink-2)]">°</span>
          </div>
        </div>
        <div>
          <label className={labelClass} htmlFor={`${id}-direction`}>{t('splitTiltDirection')}</label>
          <div className="flex items-center gap-2">
            <input id={`${id}-direction`} type="number" className={`${fieldClass} w-20`} min={0} max={359} step={15} disabled={selected.tilt === 0}
              value={selected.tiltDirection} onChange={e => update({ tiltDirection: ((Math.round(numberFrom(e.target.value, selected.tiltDirection)) % 360) + 360) % 360 })} />
            <span className="text-small text-[var(--ink-2)]">°</span>
          </div>
        </div>
      </div>

      <div className="space-y-1">
        <label className="flex items-start gap-2 text-small">
          <input type="checkbox" className="mt-0.5" checked={settings.cap} onChange={e => onChange({ ...settings, cap: e.target.checked })} aria-describedby={`${id}-cap-hint`} />
          <span className="font-semibold">{t('splitCap')}</span>
        </label>
        <p id={`${id}-cap-hint`} className="m-0 ml-6 text-caption text-[var(--ink-2)]">{t('splitCapHint')}</p>
      </div>

      <fieldset className="m-0 p-0 border-0">
        <legend className={labelClass}>{t('splitKeep')}</legend>
        <div className="flex flex-wrap gap-3 text-small">
          {(['both', 'a', 'b'] as KeepParts[]).map(keep => (
            <label key={keep} className="flex items-center gap-1">
              <input type="radio" name={`${id}-keep`} checked={settings.keep === keep} onChange={() => onChange({ ...settings, keep })} />
              {t(keep === 'both' ? 'splitKeepBoth' : keep === 'a' ? 'splitKeepA' : 'splitKeepB')}
            </label>
          ))}
        </div>
      </fieldset>

      <div>
        <label className={labelClass} htmlFor={`${id}-spread`}>{t('splitSpread')}</label>
        <input id={`${id}-spread`} type="range" className="w-full accent-[var(--accent)]" min={0} max={Math.round(Math.max(...box.max.map((v, k) => v - box.min[k]), 10) / 2)} step={1}
          value={settings.spread} onChange={e => onChange({ ...settings, spread: Number(e.target.value) })} />
      </div>
    </div>
  );
}
