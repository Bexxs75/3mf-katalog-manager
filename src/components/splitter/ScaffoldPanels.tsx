import { useId, type ReactNode } from 'react';
import { useT } from '../../i18n/LanguageContext';
import type { Translations } from '../../i18n/types';

/*
 * The tools after the plane cut, as a frame with their parameters and the
 * defaults of their libraries (colour split, fit to printer, connectors). They
 * are shown so the window has its final shape, but cannot run yet: every field
 * is read-only and the panel says so.
 */

type Key = { [K in keyof Translations]: Translations[K] extends string ? K : never }[keyof Translations];

const fieldClass = 'h-8 px-2 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel-2)] text-[var(--ink-2)] text-small tabular-nums';

function Later({ intro, children }: { intro: Key; children: ReactNode }) {
  const t = useT();
  const id = useId();
  return (
    <div className="space-y-4">
      <p className="m-0 text-small text-[var(--ink-2)]">{t(intro)}</p>
      <p id={id} role="note" className="m-0 px-3 py-2 rounded-[3px] border border-[var(--line)] bg-[var(--panel-2)] text-small">{t('splitToolLater')}</p>
      <fieldset disabled aria-describedby={id} className="m-0 p-0 border-0 space-y-3 opacity-80">{children}</fieldset>
    </div>
  );
}

function NumberRow({ label, value, unit }: { label: Key; value: number; unit: string }) {
  const t = useT();
  const id = useId();
  return (
    <div className="flex items-center gap-2">
      <label htmlFor={id} className="flex-1 text-small">{t(label)}</label>
      <input id={id} type="number" className={`${fieldClass} w-20`} defaultValue={value} readOnly />
      <span className="w-8 text-small text-[var(--ink-2)]">{unit}</span>
    </div>
  );
}

function Choice({ legend, options, value }: { legend: Key; options: Key[]; value: Key }) {
  const t = useT();
  const name = useId();
  return (
    <fieldset className="m-0 p-0 border-0">
      <legend className="block text-small font-semibold mb-1">{t(legend)}</legend>
      <div className="flex flex-wrap gap-3 text-small">
        {options.map(option => (
          <label key={option} className="flex items-center gap-1">
            <input type="radio" name={name} defaultChecked={option === value} />
            {t(option)}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

function Check({ label, checked }: { label: Key; checked: boolean }) {
  const t = useT();
  return (
    <label className="flex items-center gap-2 text-small">
      <input type="checkbox" defaultChecked={checked} />
      {t(label)}
    </label>
  );
}

/** Colour split: closing method first "patch", interlocking later (user decision). */
export function ColorSplitPanel() {
  return (
    <Later intro="splitColorIntro">
      <Choice legend="splitColorMethod" options={['splitColorMethodPatch', 'splitColorMethodInterlock']} value="splitColorMethodPatch" />
      <NumberRow label="splitColorCrumbs" value={4} unit="mm²" />
      <Check label="splitColorPlatePerColor" checked />
      <Check label="splitColorKeepPosition" checked />
      <Check label="splitAddConnectors" checked={false} />
    </Later>
  );
}

/** Fit to printer: defaults of `splitter-fit` (`FitOptions::default`, `PrinterSpec.margin`). */
export function FitPanel() {
  return (
    <Later intro="splitFitIntro">
      <NumberRow label="splitFitMargin" value={2} unit="mm" />
      <Choice legend="splitFitOrientation" options={['splitFitUpright', 'splitFitFree']} value="splitFitFree" />
      <Choice legend="splitFitPlanes" options={['splitFitAxisAligned', 'splitFitArbitrary']} value="splitFitAxisAligned" />
      <Choice legend="splitFitBedRotation" options={['splitFitStraight', 'splitFitDiagonal']} value="splitFitDiagonal" />
      <Check label="splitFitNumberFaces" checked />
      <NumberRow label="splitFitMinWall" value={2} unit="mm" />
      <NumberRow label="splitFitMinPart" value={10} unit="mm" />
      <NumberRow label="splitFitMaxParts" value={64} unit="" />
    </Later>
  );
}

/** Connectors: defaults of `splitter-connectors` (`ConnectorSpec`, `PlacementParams`). */
export function ConnectorPanel() {
  return (
    <Later intro="splitConnIntro">
      <Choice legend="splitConnShape" options={['splitConnNone', 'splitConnTriangle', 'splitConnCylinder', 'splitConnCuboid']} value="splitConnCylinder" />
      <Choice legend="splitConnPeg" options={['splitConnPegPartial', 'splitConnPegBody']} value="splitConnPegPartial" />
      <NumberRow label="splitConnClearance" value={0.2} unit="mm" />
      <NumberRow label="splitConnSize" value={5} unit="mm" />
      <NumberRow label="splitConnLength" value={5} unit="mm" />
      <NumberRow label="splitConnChamfer" value={0.5} unit="mm" />
      <NumberRow label="splitConnAreaPer" value={4} unit="cm²" />
      <NumberRow label="splitConnMinWall" value={1.2} unit="mm" />
      <NumberRow label="splitConnSpacing" value={2} unit="mm" />
    </Later>
  );
}
