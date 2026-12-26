import { useLanguage } from '../../i18n/LanguageContext';
import { useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react';

/** Reads typed text as a number. Point and comma both count as the decimal separator; half-typed text ("-", "1.", "") gives `null`. */
export function parseDecimal(text: string): number | null {
  const clean = text.trim().replace('−', '-').replace(',', '.');
  if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(clean)) return null;
  const value = Number(clean);
  return Number.isFinite(value) ? value : null;
}

/** How a value is shown once the field is left. */
const formatDecimal = (value: number, language: string) => language === 'en' ? String(value) : String(value).replace('.', ',');

interface Props {
  id: string;
  value: number;
  /** Called for every typed text that is already a complete number; half-typed text ("-", "1.") is left alone until the field is left. */
  onValue: (value: number) => void;
  className?: string;
  describedBy?: string;
  disabled?: boolean;
}

/**
 * A number field that is a text field underneath. A real `type="number"` field hands back an empty text while "-" or "1." is being
 * typed (so a controlled field wiped them) and refuses the point in some locales. Here the draft text is kept while typing and the
 * normalised value is shown after the field was left or Enter was pressed, or when something else changed the value.
 */
export function DecimalField({ id, value, onValue, className, describedBy, disabled }: Props) {
  const { language } = useLanguage();
  const [draft, setDraft] = useState(() => formatDecimal(value, language));

  // Bumped when the field is left, so the draft is replaced by the (possibly clamped) value after the parent has rendered it.
  const [settled, setSettled] = useState(0);

  // True from the moment this field hands a number to the parent until that has been rendered; the parent may clamp it, and the
  // text being typed must not be replaced by that ("0" clamped to "0.1" would break typing "0.5").
  const ownChange = useRef(false);
  const emit = (n: number) => {
    ownChange.current = true;
    queueMicrotask(() => { ownChange.current = false; });
    onValue(n);
  };

  // Any other change (handle drag, button, other plane) shows up at once, even while the field still has the focus.
  useLayoutEffect(() => {
    if (ownChange.current) ownChange.current = false;
    else setDraft(formatDecimal(value, language));
  }, [value, language]);
  useLayoutEffect(() => { if (settled > 0) setDraft(formatDecimal(value, language)); }, [settled]); // eslint-disable-line react-hooks/exhaustive-deps

  const settle = () => { setSettled(n => n + 1); };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== 'Enter') return;
    // Enter only takes the value over; it must not submit the surrounding form (that would start the split).
    event.preventDefault();
    const parsed = parseDecimal(draft);
    if (parsed !== null) emit(parsed);
    settle();
  };

  return (
    <input id={id} type="text" inputMode="decimal" autoComplete="off" spellCheck={false} className={className} value={draft} disabled={disabled}
      aria-describedby={describedBy}
      onChange={e => {
        setDraft(e.target.value);
        const parsed = parseDecimal(e.target.value);
        if (parsed !== null) emit(parsed);
      }}
      onBlur={settle}
      onKeyDown={onKeyDown} />
  );
}
