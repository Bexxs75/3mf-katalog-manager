import { useCallback, useEffect, useMemo, useRef, useState, type MutableRefObject } from 'react';
import { useT } from '../i18n/LanguageContext';
import { displayName } from '../lib/displayName';
import type { SavedParts } from '../lib/api/splitter';
import { leaveKind, planLeave, type LeaveChoice, type LeaveGuard, type SplitterControl, type SplitterGuardState } from '../lib/splitterGuard';
import type { ModelFile } from '../types';
import { isSplittableType } from './SplitModelButton';
import { SplitterWorkspace } from './SplitterWorkspace';
import { SplitterLeaveDialog } from './splitter/SplitterLeaveDialog';
import { TASKS } from './splitter/SplitTaskTiles';

type Chosen = { id: string; name: string };
type Pending = { kind: 'running' | 'unsaved'; proceed: () => void };

interface Props {
  models: ModelFile[];
  /** Model chosen by "Split model" in the detail view. */
  initialModel?: Chosen | null;
  onSaved?: (saved: SavedParts) => void;
  /** After saving to the catalog: show the new models there. */
  onShowInCatalog?: (fileIds: string[]) => void;
  /** The area registers its leave question here; App asks it before switching to another area. */
  leaveGuardRef?: MutableRefObject<LeaveGuard | null>;
}

/**
 * The splitter as its own area: model list on the left (collapsible on narrow windows), the splitter
 * content next to it with a fixed action bar. The engine ships with the app; if it does not start, the
 * content shows the message and greys out the tools. Switching model or leaving with a running calculation
 * or an unsaved result asks first.
 */
export function SplitterView({ models, initialModel, onSaved, onShowInCatalog, leaveGuardRef }: Props) {
  const t = useT();
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState<Chosen | null>(initialModel ?? null);
  const [listOpen, setListOpen] = useState(false);
  useEffect(() => { if (initialModel) setSelected(initialModel); }, [initialModel]);

  const control = useRef<SplitterControl | null>(null);
  const guardState = useRef<SplitterGuardState>({ running: false, unsaved: false });
  const onGuardChange = useCallback((state: SplitterGuardState) => { guardState.current = state; }, []);
  const [pending, setPending] = useState<Pending | null>(null);
  const [leaving, setLeaving] = useState(false);

  /** Runs `proceed` now, or after the user's answer. True when the question was asked. */
  const requestLeave = useCallback<LeaveGuard>(proceed => {
    const kind = leaveKind(guardState.current);
    if (kind === 'none') { proceed(); return false; }
    setPending({ kind, proceed });
    return true;
  }, []);
  useEffect(() => {
    if (!leaveGuardRef) return;
    leaveGuardRef.current = requestLeave;
    return () => { leaveGuardRef.current = null; };
  }, [leaveGuardRef, requestLeave]);

  const choose = async (choice: LeaveChoice) => {
    if (!pending) return;
    const plan = planLeave(pending.kind, choice);
    if (!plan.proceed) { setPending(null); return; }
    if (plan.save) {
      setLeaving(true);
      const saved = await control.current?.save().catch(() => false);
      setLeaving(false);
      if (!saved) { setPending(null); return; }
    }
    if (plan.cancelRun) control.current?.cancelRun();
    const { proceed } = pending;
    setPending(null);
    proceed();
  };

  const pick = (model: Chosen) => {
    if (selected?.id === model.id) { setListOpen(false); return; }
    requestLeave(() => { setSelected(model); setListOpen(false); });
  };

  const list = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return models
      .filter(m => isSplittableType(m.fileType) && (!needle || displayName(m.name).toLowerCase().includes(needle)))
      .sort((a, b) => displayName(a.name).localeCompare(displayName(b.name)));
  }, [models, query]);

  return (
    <div className="relative flex-1 min-h-0 flex flex-row">
      <aside aria-label={t('splitterAreaPick')}
        className={`${listOpen ? 'flex absolute inset-y-0 left-0 z-20 shadow-[var(--shadow)] min-[1100px]:static min-[1100px]:shadow-none' : 'hidden min-[1100px]:flex'} flex-none w-[280px] flex-col min-h-0 border-r border-[var(--line)] bg-[var(--panel)]`}>
        <div className="p-3 space-y-2 border-b border-[var(--line)]">
          <h2 className="m-0 text-body font-semibold">{t('railSplitter')}</h2>
          <input type="search" value={query} onChange={e => setQuery(e.target.value)} aria-label={t('splitterAreaSearch')} placeholder={t('splitterAreaSearch')}
            className="w-full h-8 px-2 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-small text-[var(--ink)]" />
        </div>
        {list.length === 0
          ? <p className="m-0 p-3 text-small text-[var(--ink-2)]">{t('splitterAreaNoModels')}</p>
          : <ul className="m-0 p-1 list-none overflow-y-auto min-h-0 flex-1">
            {list.map(m => (
              <li key={m.id}>
                <button type="button" aria-pressed={selected?.id === m.id} onClick={() => pick({ id: m.id, name: m.name })}
                  className={`w-full text-left px-2 py-1.5 rounded-[3px] text-small break-words cursor-pointer focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${selected?.id === m.id ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-semibold' : 'text-[var(--ink)] hover:bg-[var(--panel-2)]'}`}>
                  {displayName(m.name)}
                </button>
              </li>
            ))}
          </ul>}
      </aside>

      <main className="flex-1 min-w-0 min-h-0 flex flex-col">
        <div className="flex-none min-[1100px]:hidden px-4 py-2 border-b border-[var(--line)]">
          <button type="button" aria-expanded={listOpen} onClick={() => setListOpen(open => !open)}
            className="h-8 px-3 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-small font-semibold text-[var(--ink)] cursor-pointer hover:border-[var(--accent)]">
            {t('splitterAreaPick')}{selected ? ` · ${displayName(selected.name)}` : ''}
          </button>
        </div>
        {!selected
          ? <section aria-labelledby="splitter-empty" className="flex-1 min-h-0 overflow-y-auto p-4 space-y-3 max-w-[560px]">
            <h3 id="splitter-empty" className="m-0 text-body font-semibold">{t('splitterAreaEmptyTitle')}</h3>
            <p className="m-0 text-small text-[var(--ink-2)]">{t('splitterAreaEmptyText')}</p>
            <ul aria-label={t('splitToolsLabel')} className="m-0 p-0 list-none grid gap-2 border-0">
              {TASKS.map(task => <li key={task.id} className="px-3 py-2 rounded-[3px] border border-[var(--line)] bg-[var(--panel-2)]">
                <span className="block text-small font-semibold text-[var(--ink)]">{t(task.label)}</span>
                <span className="block text-small text-[var(--ink-2)]">{t(task.hint)}</span>
              </li>)}
            </ul>
          </section>
          : <SplitterWorkspace key={selected.id} fileId={selected.id} modelName={selected.name} onSaved={onSaved} areaMode
              controlRef={control} onGuardChange={onGuardChange} onShowInCatalog={onShowInCatalog}
              shell={({ body, footer }) => <>
                <div className="flex-1 min-h-0 overflow-y-auto p-4">{body}</div>
                <div className="flex-none px-4 py-3 border-t border-[var(--line)] bg-[var(--panel)]">{footer}</div>
              </>} />}
      </main>
      {pending && <SplitterLeaveDialog kind={pending.kind} busy={leaving} onChoose={choice => void choose(choice)} />}
    </div>
  );
}
