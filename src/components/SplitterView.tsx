import { useCallback, useEffect, useMemo, useState } from 'react';
import { useT } from '../i18n/LanguageContext';
import { useAddonStatus } from '../hooks/useAddonStatus';
import { displayName } from '../lib/displayName';
import type { SavedParts } from '../lib/api/splitter';
import type { ModelFile } from '../types';
import { catalogActionButton } from './CatalogActionDialog';
import { isSplittableType } from './SplitModelButton';
import { SplitterWorkspace } from './SplitterWorkspace';

interface Props {
  models: ModelFile[];
  /** Model chosen by "Split model" in the detail view. */
  initialModel?: { id: string; name: string } | null;
  onSaved?: (saved: SavedParts) => void;
  onGoToAddons: () => void;
}

const TOOL_LABELS = ['splitToolPlane', 'splitToolColor', 'splitToolFit', 'splitToolConnectors'] as const;

/**
 * The splitter as its own area: model list on the left, the splitter content next to it. The add-on being
 * missing is shown here instead of hiding the area, with the tools greyed out.
 */
export function SplitterView({ models, initialModel, onSaved, onGoToAddons }: Props) {
  const t = useT();
  const { status, loading, error, refresh } = useAddonStatus();
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState<{ id: string; name: string } | null>(initialModel ?? null);
  useEffect(() => { if (initialModel) setSelected(initialModel); }, [initialModel]);

  const ready = !!status && status.available && status.state === 'installed';
  const unavailable = !ready && !loading && (!!error || !!status);
  const retry = useCallback(() => { void refresh(); }, [refresh]);

  const list = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return models
      .filter(m => isSplittableType(m.fileType) && (!needle || displayName(m.name).toLowerCase().includes(needle)))
      .sort((a, b) => displayName(a.name).localeCompare(displayName(b.name)));
  }, [models, query]);

  return (
    <div className="flex-1 min-h-0 flex flex-row">
      <aside aria-label={t('splitterAreaPick')} className="flex-none w-[280px] flex flex-col min-h-0 border-r border-[var(--line)] bg-[var(--panel)]">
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
                <button type="button" aria-pressed={selected?.id === m.id} onClick={() => setSelected({ id: m.id, name: m.name })}
                  className={`w-full text-left px-2 py-1.5 rounded-[3px] text-small break-words cursor-pointer focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${selected?.id === m.id ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-semibold' : 'text-[var(--ink)] hover:bg-[var(--panel-2)]'}`}>
                  {displayName(m.name)}
                </button>
              </li>
            ))}
          </ul>}
      </aside>

      <main className="flex-1 min-w-0 min-h-0 overflow-y-auto p-4">
        {unavailable && <section aria-labelledby="splitter-unavailable" className="mb-4 p-3 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel-2)] space-y-2">
          <h3 id="splitter-unavailable" role="alert" className="m-0 text-body font-semibold">{t('splitterAreaUnavailableTitle')}</h3>
          <p className="m-0 text-small text-[var(--ink-2)]">{t('splitterAreaUnavailableText')}</p>
          <div className="flex flex-wrap gap-2">
            <button type="button" className={catalogActionButton} onClick={retry}>{t('splitterRetry')}</button>
            <button type="button" className={catalogActionButton} onClick={onGoToAddons}>{t('splitterGoToAddons')}</button>
          </div>
        </section>}
        {!selected
          ? <section aria-labelledby="splitter-empty" className="space-y-3 max-w-[560px]">
            <h3 id="splitter-empty" className="m-0 text-body font-semibold">{t('splitterAreaEmptyTitle')}</h3>
            <p className="m-0 text-small text-[var(--ink-2)]">{t('splitterAreaEmptyText')}</p>
            <ul aria-label={t('splitToolsLabel')} className="m-0 p-0 list-none grid grid-cols-2 gap-2 border-0">
              {TOOL_LABELS.map((label, n) => <li key={label} className="px-2 py-1 text-small font-semibold rounded-[3px] border border-[var(--line)] bg-[var(--panel-2)] text-[var(--ink-3)]"><span className="text-caption mr-1">{n + 1}</span>{t(label)}</li>)}
            </ul>
          </section>
          : unavailable
            ? <ul aria-label={t('splitToolsLabel')} className="m-0 p-0 list-none grid grid-cols-2 gap-2 max-w-[400px]">
              {TOOL_LABELS.map((label, n) => <li key={label}><button type="button" disabled className="w-full min-h-9 px-2 py-1 text-left text-small font-semibold rounded-[3px] border border-[var(--line)] bg-[var(--panel-2)] text-[var(--ink-3)] opacity-60"><span className="text-caption mr-1">{n + 1}</span>{t(label)}</button></li>)}
            </ul>
            : ready
              ? <SplitterWorkspace key={selected.id} fileId={selected.id} modelName={selected.name} onSaved={onSaved} onGoToAddons={onGoToAddons}
                shell={({ body, footer }) => <div className="space-y-4">{body}{footer}</div>} />
              : <p role="status" className="m-0 text-small">{t('splitterStarting')}</p>}
      </main>
    </div>
  );
}
