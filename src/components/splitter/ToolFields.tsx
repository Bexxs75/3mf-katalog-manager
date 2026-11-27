import { useId } from 'react';

export const fieldClass = 'min-w-0 max-w-full h-8 px-2 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] text-small tabular-nums';

export function NumberField({ label, value, onChange, min, max, step = 0.1, unit, disabled }: {
  label: string; value: number; onChange?: (value: number) => void; min: number; max?: number; step?: number; unit?: string; disabled?: boolean;
}) {
  const id = useId();
  return <div className="flex flex-wrap items-center gap-2 text-small">
    <label className="flex-1" htmlFor={id}>{label}</label>
    <input id={id} className={`${fieldClass} w-24`} type="number" required min={min} max={max} step={step}
      value={Number.isNaN(value) ? '' : value} disabled={disabled} readOnly={!onChange}
      onChange={e => onChange?.(e.target.valueAsNumber)} />
    {unit && <span className="text-[var(--ink-2)]">{unit}</span>}
  </div>;
}
