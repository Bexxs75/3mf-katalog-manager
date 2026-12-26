import { useState } from 'react';
import { useLanguage, useT } from '../i18n/LanguageContext';

/** Trashing or removing at least this many models at once needs an extra tick (issue #100). */
export const BULK_DELETE_EXTRA_CONFIRM_FROM = 20;

/** Shows the count inside a confirmation sentence in bold accent colour, so it cannot be overlooked. */
export function HighlightedCount({ sentence, count }: { sentence: string; count: number }) {
  const { language } = useLanguage();
  const countText = new Intl.NumberFormat(language).format(count);
  const at = sentence.indexOf(countText);
  if (at < 0) return <>{sentence}</>;
  return <>{sentence.slice(0, at)}<strong data-testid="bulk-delete-count" className="font-bold tabular-nums text-[var(--accent)]">{countText}</strong>{sentence.slice(at + countText.length)}</>;
}

/**
 * State of the extra tick. `resetKey` stands for the opened confirmation: whenever it or the
 * count changes, the tick is cleared again. `blocked` is true while the tick is required but missing.
 */
export function useBulkDeleteTick(count: number, resetKey: unknown) {
  const [ticked, setTicked] = useState(false);
  const [previous, setPrevious] = useState({ count, resetKey });
  if (previous.count !== count || !Object.is(previous.resetKey, resetKey)) {
    setPrevious({ count, resetKey });
    setTicked(false);
  }
  const needsTick = count >= BULK_DELETE_EXTRA_CONFIRM_FROM;
  return { needsTick, ticked, setTicked, blocked: needsTick && !ticked };
}

/** The extra checkbox; renders nothing below the threshold. `label` names the action it confirms. */
export function BulkDeleteTick({ count, ticked, onChange, disabled, label = 'bulkDeleteTickLabel' }: {
  count: number; ticked: boolean; onChange: (ticked: boolean) => void; disabled?: boolean;
  label?: 'bulkDeleteTickLabel' | 'removeCatalogTickLabel' | 'removeCatalogTickLabelFinal' | 'removeAllTagsTickLabel';
}) {
  const t = useT();
  const { language } = useLanguage();
  if (count < BULK_DELETE_EXTRA_CONFIRM_FROM) return null;
  return (
    <label className="flex items-center gap-2 text-small font-medium text-[var(--ink)] cursor-pointer">
      <input type="checkbox" checked={ticked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      {t(label).replace('{count}', new Intl.NumberFormat(language).format(count))}
    </label>
  );
}
