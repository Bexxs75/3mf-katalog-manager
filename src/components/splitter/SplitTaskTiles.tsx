import { useId } from 'react';
import { Icon, type IconName } from '../Icon';
import { useT } from '../../i18n/LanguageContext';
import type { Translations } from '../../i18n/types';
import type { Tool } from './ToolAction';

type Key = { [K in keyof Translations]: Translations[K] extends string ? K : never }[keyof Translations];

export const TASKS: { id: Tool; label: Key; hint: Key }[] = [
  { id: 'plane', label: 'splitToolPlane', hint: 'splitTaskPlaneHint' },
  { id: 'color', label: 'splitToolColor', hint: 'splitTaskColorHint' },
  { id: 'paint', label: 'splitToolPaint', hint: 'splitTaskPaintHint' },
  { id: 'fit', label: 'splitToolFit', hint: 'splitTaskFitHint' },
  { id: 'connectors', label: 'splitToolConnectors', hint: 'splitTaskConnectorsHint' },
  { id: 'check', label: 'splitToolCheck', hint: 'splitTaskCheckHint' },
];

// Drawn in the current text colour; the accent marks the part of the picture the tool is about.
const ICONS: Record<Tool, IconName> = {
  plane: 'split-plane', color: 'split-color', paint: 'split-paint', fit: 'split-fit', connectors: 'split-connectors', check: 'split-check',
};

/** The tile icons are larger than the 24 px set, so they draw with a thinner line. */
export const TILE_ICON_SIZE = 40;
export const TILE_ICON_STROKE = 1.3;

export function SplitToolIcon({ tool, className, size = TILE_ICON_SIZE }: { tool: Tool; className?: string; size?: number }) {
  return <Icon name={ICONS[tool]} size={size} strokeWidth={size > 28 ? TILE_ICON_STROKE : 1.8} className={className} />;
}

interface Props {
  selected: Tool | null;
  onPick: (tool: Tool) => void;
  /** Tools that cannot be used now, with the reason that is shown under the tiles and read out. */
  locked?: Partial<Record<Tool, Key>>;
  /** All tiles wait (a calculation is running); no reason needed. */
  busy?: boolean;
}

/**
 * The splitter's tools as a fixed row of tiles, always visible. A locked tile stays focusable and
 * greyed out, and says why it is locked; a click on it does nothing.
 */
export function SplitToolTiles({ selected, onPick, locked, busy }: Props) {
  const t = useT();
  const id = useId();
  const reasons = TASKS.filter(task => locked?.[task.id]);
  // One shared reason (the splitter is not running) is said once, not per tile.
  const shared = reasons.length === TASKS.length && reasons.every(task => locked![task.id] === locked![TASKS[0].id]);
  return (
    <div className="space-y-2">
      <ul aria-label={t('splitToolsLabel')} className="m-0 p-0 list-none grid grid-cols-3 gap-2">
        {TASKS.map(task => {
          const reason = locked?.[task.id];
          const on = selected === task.id;
          return <li key={task.id} className="min-w-0">
            <button type="button" aria-pressed={on} aria-disabled={!!reason || undefined} disabled={busy}
              aria-describedby={`${id}-${task.id}`} title={t(reason ?? task.hint)}
              onClick={() => { if (!reason) onPick(task.id); }}
              className={`w-full h-full min-h-[76px] px-1 py-2 flex flex-col items-center justify-start gap-1 rounded-[4px] border text-center text-caption font-semibold leading-tight hyphens-auto break-words focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-[var(--accent)] disabled:cursor-default disabled:opacity-60 ${reason
                ? 'border-[var(--line)] bg-[var(--panel-2)] text-[var(--ink-3)] cursor-not-allowed'
                : on
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--ink)] shadow-[inset_0_0_0_1px_var(--accent)] cursor-pointer'
                  : 'border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] cursor-pointer hover:border-[var(--accent)] hover:bg-[var(--accent-soft)]'}`}>
              <SplitToolIcon tool={task.id} className={reason ? 'opacity-50' : undefined} />
              <span>{t(task.label)}</span>
            </button>
            <span id={`${id}-${task.id}`} hidden>{t(reason ?? task.hint)}</span>
          </li>;
        })}
      </ul>
      {shared ? <p className="m-0 text-caption text-[var(--ink-2)]">{t(locked![TASKS[0].id]!)}</p>
        : reasons.map(task => <p key={task.id} className="m-0 text-caption text-[var(--ink-2)]">
          <span className="font-semibold text-[var(--ink)]">{t(task.label)}:</span> {t(locked![task.id]!)}
        </p>)}
    </div>
  );
}
