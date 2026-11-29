import { useT } from '../../i18n/LanguageContext';
import type { Translations } from '../../i18n/types';
import type { Tool } from './ToolAction';

type Key = { [K in keyof Translations]: Translations[K] extends string ? K : never }[keyof Translations];

export const TASKS: { id: Tool; label: Key; hint: Key }[] = [
  { id: 'plane', label: 'splitToolPlane', hint: 'splitTaskPlaneHint' },
  { id: 'color', label: 'splitToolColor', hint: 'splitTaskColorHint' },
  { id: 'fit', label: 'splitToolFit', hint: 'splitTaskFitHint' },
  { id: 'connectors', label: 'splitToolConnectors', hint: 'splitTaskConnectorsHint' },
];

/** "What do you want to do?" with one sentence per task. A locked task says why it is locked. */
export function SplitTaskTiles({ onPick, locked, disabled }: { onPick: (tool: Tool) => void; locked?: Partial<Record<Tool, Key>>; disabled?: boolean }) {
  const t = useT();
  return (
    <section aria-labelledby="split-tasks-title" className="space-y-2">
      <h3 id="split-tasks-title" className="m-0 text-body font-semibold">{t('splitTasksTitle')}</h3>
      <ul aria-label={t('splitToolsLabel')} className="m-0 p-0 list-none grid gap-2 sm:grid-cols-2">
        {TASKS.map(task => {
          const reason = locked?.[task.id];
          return <li key={task.id}>
            <button type="button" disabled={disabled || !!reason} onClick={() => onPick(task.id)}
              className="w-full h-full text-left p-3 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] cursor-pointer hover:border-[var(--accent)] hover:bg-[var(--accent-soft)] disabled:cursor-default disabled:opacity-60 disabled:hover:border-[var(--line-strong)] disabled:hover:bg-[var(--panel)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]">
              <span className="block text-body font-semibold">{t(task.label)}</span>
              <span className="block mt-1 text-small text-[var(--ink-2)]">{t(task.hint)}</span>
              {reason && <span className="block mt-1 text-small text-[var(--ink)]">{t(reason)}</span>}
            </button>
          </li>;
        })}
      </ul>
    </section>
  );
}
