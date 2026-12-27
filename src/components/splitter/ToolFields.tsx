import { useId, type ReactNode } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { DecimalField, type NumberCommit } from './DecimalField';
import { Icon } from '../Icon';

export const fieldClass = 'min-w-0 max-w-full h-8 px-2 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] text-small tabular-nums';

export function NumberField({ label, value, onChange, min, max, step = 0.1, unit, disabled, describedBy, commit }: {
  label: string; value: number; onChange?: (value: number) => void; min: number; max?: number; step?: number; unit?: string; disabled?: boolean;
  /** Id of a hint read out with the field. */
  describedBy?: string; commit?: NumberCommit;
}) {
  const id = useId();
  const t = useT();
  return <div className="flex flex-wrap items-center gap-2 text-small">
    <label className="flex-1" htmlFor={id}>{label}</label>
    <DecimalField id={id} className={`${fieldClass} w-24`} value={value} onValue={onChange}
      disabled={disabled} commit={commit} describedBy={describedBy} constraints={{ min, max, step, message: t('splitInvalidNumber') }} />
    {unit && <span className="text-[var(--ink-2)]">{unit}</span>}
  </div>;
}

/** Settings most people never need; closed until opened, or opened from the start when one of them is in use. */
export function Advanced({ children, defaultOpen, label }: { children: ReactNode; defaultOpen?: boolean; label?: string }) {
  const t = useT();
  return <details open={defaultOpen} className="group rounded-[3px] border border-[var(--line)] px-2 [&[open]]:pb-3">
    <summary className="flex items-center min-h-8 cursor-pointer text-small font-semibold list-none [&::-webkit-details-marker]:hidden focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]">
      <span aria-hidden="true" className="inline-flex mr-1.5 text-[var(--ink-2)] transition-transform -rotate-90 group-open:rotate-0"><Icon name="chevron" size={14} /></span>{label ?? t('splitAdvanced')}
    </summary>
    <div className="space-y-4 pt-2">{children}</div>
  </details>;
}
