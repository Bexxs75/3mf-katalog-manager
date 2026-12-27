import { useLanguage } from '../../i18n/LanguageContext';
import { createContext, useContext, useLayoutEffect, useRef, useState, type Dispatch, type KeyboardEvent, type SetStateAction } from 'react';

/** Reads typed text as a number. Point and comma both count as the decimal separator; half-typed text ("-", "1.", "") gives `null`. */
export function parseDecimal(text: string): number | null {
  const clean = text.trim().replace('−', '-').replace(',', '.');
  if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(clean)) return null;
  const value = Number(clean);
  return Number.isFinite(value) ? value : null;
}

/** How a value is shown once the field is left. */
const formatDecimal = (value: number, language: string) => Number.isNaN(value) ? '' : language === 'en' ? String(value) : String(value).replace('.', ',');

/** Range mode allows any in-bounds coordinate. Blur mode defers stepped settings until blur or Enter. */
export type NumberCommit = 'range' | 'blur';

// A group can block its action even when the owner ignores invalid drafts.
export const InvalidDecimalCount = createContext<Dispatch<SetStateAction<number>> | null>(null);

type Limits = { min: number; max?: number; step: number };

export function isValidDecimal(value: number | null, constraints?: Limits, commit?: NumberCommit) {
  if (value === null || !Number.isFinite(value)) return false;
  if (!constraints) return true;
  const { min, max, step } = constraints;
  if (value < min || (max !== undefined && value > max)) return false;
  // Range fields step independently of their origin.
  if (commit === 'range') return true;
  const steps = (value - min) / step;
  return Math.abs(steps - Math.round(steps)) <= 1e-8;
}

interface Props {
  /** Keep invalid drafts local. In blur mode also defer valid edits until blur or Enter. */
  commit?: NumberCommit;
  id: string;
  value: number;
  /** Called for every typed text that is already a complete number; half-typed text ("-", "1.") is left alone until the field is left. */
  onValue?: (value: number) => void;
  /** Required tool settings also report invalid drafts as NaN and participate in native form validation. */
  constraints?: Limits & { message: string };
  className?: string;
  describedBy?: string;
  disabled?: boolean;
}

/**
 * A number field that is a text field underneath. A real `type="number"` field hands back an empty text while "-" or "1." is being
 * typed (so a controlled field wiped them) and refuses the point in some locales. Here the draft text is kept while typing and the
 * normalised value is shown after the field was left or Enter was pressed, or when something else changed the value.
 */
export function DecimalField({ id, value, onValue, className, describedBy, disabled, constraints, commit }: Props) {
  const { language } = useLanguage();
  const [draft, setDraft] = useState(() => formatDecimal(value, language));

  // Bumped when the field is left, so the draft is replaced by the (possibly clamped) value after the parent has rendered it.
  const [settled, setSettled] = useState(0);

  const rangeStart = useRef<number | null>(null);

  // True from the moment this field hands a number to the parent until that has been rendered; the parent may clamp it, and the
  // text being typed must not be replaced by that ("0" clamped to "0.1" would break typing "0.5").
  const ownChange = useRef(false);
  const emit = (n: number) => {
    ownChange.current = true;
    queueMicrotask(() => { ownChange.current = false; });
    onValue?.(n);
  };

  // Any other change (handle drag, button, other plane) shows up at once, even while the field still has the focus.
  useLayoutEffect(() => {
    if (ownChange.current) ownChange.current = false;
    else {
      rangeStart.current = null;
      setDraft(formatDecimal(value, language));
    }
  }, [value, language]);
  useLayoutEffect(() => { if (settled > 0) setDraft(formatDecimal(value, language)); }, [settled]); // eslint-disable-line react-hooks/exhaustive-deps

  const input = useRef<HTMLInputElement>(null);
  const invalid = !!constraints && !isValidDecimal(parseDecimal(draft), constraints, commit);
  useLayoutEffect(() => {
    input.current?.setCustomValidity(invalid && constraints ? constraints.message : '');
  }, [invalid, constraints]);

  const updateCount = useContext(InvalidDecimalCount);
  // Only junk or out-of-range blocks: a click into the model sets values off the field's step.
  const blocking = !!constraints && !isValidDecimal(parseDecimal(draft), constraints, 'range');
  useLayoutEffect(() => {
    if (!blocking || !updateCount) return;
    updateCount(count => count + 1);
    return () => updateCount(count => count - 1);
  }, [blocking, updateCount]);

  const settle = () => { rangeStart.current = null; setSettled(n => n + 1); };
  // Only Enter asks for the native bubble: on blur it would pull the focus back and trap the user in the field.
  const finish = (report: boolean) => {
    if (commit && invalid) {
      if (report) input.current?.reportValidity();
      return;
    }
    const parsed = parseDecimal(draft);
    if (parsed !== null && onValue && (!commit || (commit === 'blur' && parsed !== value))) emit(parsed);
    settle();
  };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (!onValue || disabled) return;
    if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
      event.preventDefault();
      // Fields without limits step by 1; their parent clamps the value.
      const { min = -Infinity, max = Infinity, step = 1 } = constraints ?? {};
      const current = parseDecimal(draft);
      const next = current === null ? (constraints ? min : value) : current + (event.key === 'ArrowUp' ? step : -step);
      emit(Math.min(max, Math.max(min, Number(next.toPrecision(15)))));
      settle();
      return;
    }
    if (event.key !== 'Enter') return;
    // Enter only takes the value over; it must not submit the surrounding form (that would start the split).
    event.preventDefault();
    finish(true);
  };

  // WebKitGTK never shows the native validity bubble, so the message is also written under the field.
  return (
    <><input ref={input} id={id} required={!!constraints} readOnly={!onValue} type="text" inputMode="decimal" autoComplete="off" spellCheck={false} className={className} value={draft} disabled={disabled}
      aria-describedby={describedBy}
      onChange={e => {
        setDraft(e.target.value);
        const parsed = parseDecimal(e.target.value);
        if (commit === 'blur') return;
        if (commit === 'range') {
          // A valid prefix previews the position only while the draft stays valid.
          rangeStart.current ??= value;
          if (!isValidDecimal(parsed, constraints, commit)) {
            if (value !== rangeStart.current) emit(rangeStart.current);
            return;
          }
        }
        if (parsed !== null) emit(parsed);
        else if (constraints) emit(NaN);
      }}
      onBlur={commit ? () => finish(false) : () => { if (!invalid) settle(); }}
      onKeyDown={onKeyDown} />
    {invalid && constraints && <span role="alert" className="order-last basis-full w-full text-caption text-[var(--crit)]">{constraints.message}</span>}</>
  );
}
