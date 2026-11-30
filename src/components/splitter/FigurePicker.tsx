import { useId } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { toggleFigure, type FigureRow } from '../../lib/splitFigures';
import { Icon } from '../Icon';
import { useNumberFormat } from './useFormat';

interface Props {
  rows: FigureRow[];
  /** The chosen figures; `null` means all of them. */
  chosen: ReadonlySet<number> | null;
  onChosen: (next: Set<number> | null) => void;
  /** The figure under the pointer, here or in the 3D view. */
  hovered: number | null;
  onHover: (id: number | null) => void;
  disabled?: boolean;
}

/**
 * The figures of a file with several: which of them the tools work on. Every figure is a row with
 * a checkbox; pointing at a row outlines the figure in the 3D view and the other way round.
 */
export function FigurePicker({ rows, chosen, onChosen, hovered, onHover, disabled }: Props) {
  const t = useT();
  const num = useNumberFormat();
  const id = useId();
  const isChosen = (objectId: number) => !chosen || chosen.has(objectId);
  const count = rows.filter(r => isChosen(r.objectId)).length;
  return (
    <section aria-labelledby={`${id}-title`} className="space-y-2" onMouseLeave={() => onHover(null)}>
      <div className="flex items-baseline justify-between gap-2">
        <h3 id={`${id}-title`} className="m-0 text-body font-semibold">
          <Icon name="figures" size={18} className="mr-1.5 -mt-0.5" />{t('splitFigures')} <span className="text-caption font-normal text-[var(--ink-2)] tabular-nums">· {t('splitFiguresChosen').replace('{0}', num(count)).replace('{1}', num(rows.length))}</span>
        </h3>
        <button type="button" disabled={disabled || !chosen} onClick={() => onChosen(null)}
          className="min-h-7 px-1 border-0 bg-transparent text-small font-semibold text-[var(--accent)] underline-offset-2 hover:underline cursor-pointer disabled:opacity-50 disabled:cursor-default focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]">
          {t('splitFiguresAll')}
        </button>
      </div>
      <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitFiguresHint')}</p>
      <ul className="m-0 p-0 list-none max-h-56 overflow-y-auto rounded-[4px] border border-[var(--line)] divide-y divide-[var(--line)]">
        {rows.map(row => {
          const on = isChosen(row.objectId);
          const last = on && count === 1;
          const details = [row.plate !== null ? t('splitFigurePlate').replace('{0}', String(row.plate)) : null,
            row.triangles ? t(row.exact ? 'splitTriangles' : 'splitFigureTrianglesPreview').replace('{0}', num(row.triangles)) : null].filter(Boolean).join(' · ');
          return (
            <li key={row.objectId} onMouseEnter={() => onHover(row.objectId)}
              className={`${hovered === row.objectId ? 'bg-[var(--accent-soft)]' : on ? 'bg-[var(--panel)]' : 'bg-[var(--panel-2)]'}`}>
              <label className={`flex items-center gap-2 px-2 py-1.5 min-h-9 ${disabled || last ? 'cursor-default' : 'cursor-pointer'}`} title={last ? t('splitFigureLast') : undefined}>
                <input type="checkbox" className="w-4 h-4 shrink-0 accent-[var(--accent)]" checked={on} disabled={disabled || last}
                  onFocus={() => onHover(row.objectId)} onBlur={() => onHover(null)}
                  onChange={() => onChosen(toggleFigure(rows, chosen, row.objectId))} />
                <span className="min-w-0 flex-1">
                  <span className={`block text-small truncate ${on ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-2)]'}`} title={row.label}>{row.label}</span>
                  {details && <span className="block text-caption text-[var(--ink-2)] tabular-nums">{details}</span>}
                </span>
              </label>
            </li>
          );
        })}
      </ul>
      <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitFiguresPickHint')}</p>
    </section>
  );
}
