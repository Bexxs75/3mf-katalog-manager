import { useT } from '../../i18n/LanguageContext';
import type { SplitFigure } from '../../lib/api/splitter';
import { useNumberFormat } from './useFormat';

/**
 * What happens to the extra volumes of a slicer project: modifiers, support blockers and enforcers
 * are left out (the parts keep only the printable shape), negative volumes are taken away from the
 * model. Nothing when the file has none.
 */
export function VolumesNotice({ figures }: { figures: SplitFigure[] }) {
  const t = useT();
  const num = useNumberFormat();
  const sum = (pick: (f: SplitFigure) => number | null | undefined) => (figures ?? []).reduce((n, f) => n + (pick(f) ?? 0), 0);
  const modifiers = sum(f => f.modifierVolumes);
  const negatives = sum(f => f.negativeVolumes);
  if (!modifiers && !negatives) return null;
  return (
    <div role="note" className="space-y-1 rounded-[4px] border border-[var(--line)] bg-[var(--panel-2)] p-2 text-small text-[var(--ink)]">
      {modifiers > 0 && <p className="m-0">{t('splitModifiersLeftOut').replace('{0}', num(modifiers))}</p>}
      {negatives > 0 && <p className="m-0">{t('splitNegativeVolumesApplied').replace('{0}', num(negatives))}</p>}
    </div>
  );
}
