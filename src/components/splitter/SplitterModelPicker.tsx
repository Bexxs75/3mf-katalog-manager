import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { useFormatCount, useT } from '../../i18n/LanguageContext';
import { displayName } from '../../lib/displayName';
import { modelFileType } from '../../lib/stlExport';
import { resolveDisplayImage } from '../../lib/resolveDisplayImage';
import { useModelImages } from '../../hooks/useModelImages';
import { CatalogActionDialog } from '../CatalogActionDialog';
import type { ModelFile } from '../../types';
import { Icon } from '../Icon';

/** Pictures are fetched for the first rows only; the rest show a placeholder until the search narrows them down. */
const IMAGE_ROWS = 40;

interface Props {
  models: ModelFile[];
  selectedId?: string;
  onPick: (model: { id: string; name: string }) => void;
  onClose: () => void;
}

/**
 * Picks the one model the splitter works on: a search field and a list with picture and name.
 * Arrow keys move through the list while the search field keeps the focus, Enter opens the model.
 */
export function SplitterModelPicker({ models, selectedId, onPick, onClose }: Props) {
  const t = useT();
  const count = useFormatCount();
  const id = useId();
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const listRef = useRef<HTMLUListElement>(null);
  const hits = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return needle ? models.filter(m => displayName(m.name).toLowerCase().includes(needle)) : models;
  }, [models, query]);
  useEffect(() => {
    const index = query ? 0 : Math.max(0, hits.findIndex(m => m.id === selectedId));
    setActive(index);
  }, [query, hits, selectedId]);
  useEffect(() => {
    listRef.current?.querySelector(`[data-index="${active}"]`)?.scrollIntoView?.({ block: 'nearest' });
  }, [active]);
  const images = useModelImages(hits.slice(0, IMAGE_ROWS).map(m => m.id));
  const choose = (model: ModelFile | undefined) => { if (model) onPick({ id: model.id, name: model.name }); };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'ArrowDown') { event.preventDefault(); setActive(a => Math.min(hits.length - 1, a + 1)); }
    else if (event.key === 'ArrowUp') { event.preventDefault(); setActive(a => Math.max(0, a - 1)); }
    else if (event.key === 'Home' && event.ctrlKey) { event.preventDefault(); setActive(0); }
    else if (event.key === 'End' && event.ctrlKey) { event.preventDefault(); setActive(hits.length - 1); }
    else if (event.key === 'Enter') { event.preventDefault(); choose(hits[active]); }
  };
  const optionId = (index: number) => `${id}-option-${index}`;

  return (
    <CatalogActionDialog title={t('splitterAreaPick')} onClose={onClose} closeLabel={t('splitterClose')}>
      <div className="space-y-2">
        <input data-initial-focus type="search" spellCheck={false} autoCorrect="off" autoCapitalize="off" value={query} onChange={e => setQuery(e.target.value)} onKeyDown={onKeyDown}
          role="combobox" aria-expanded aria-controls={`${id}-list`} aria-autocomplete="list" aria-activedescendant={hits.length ? optionId(active) : undefined}
          aria-label={t('splitterAreaSearch')} placeholder={t('splitterAreaSearch')}
          className="w-full h-9 px-3 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-body text-[var(--ink)] outline-none focus:border-[var(--accent)]" />
        <p className="m-0 text-caption text-[var(--ink-2)]" aria-live="polite">{count(t('splitterPickCount'), hits.length)}</p>
        {/* A fixed height: the dialog stays where it is while the search narrows the list down. */}
        <div data-testid="split-picker-frame" className="h-[min(60vh,480px)]">
        {hits.length === 0
          ? <p className="m-0 py-6 text-center text-small text-[var(--ink-2)]">{t('splitterAreaNoModels')}</p>
          : <ul ref={listRef} id={`${id}-list`} role="listbox" aria-label={t('splitterAreaPick')} className="m-0 p-1 list-none max-h-full overflow-y-auto rounded-[3px] border border-[var(--line)] space-y-0.5">
            {hits.map((m, index) => {
              const image = index < IMAGE_ROWS ? resolveDisplayImage(m, 'thumbnail', images.get(m.id)) : null;
              return <li key={m.id} id={optionId(index)} data-index={index} role="option" aria-selected={index === active}
                onMouseMove={() => setActive(index)} onClick={() => choose(m)}
                className={`flex items-center gap-3 px-2 py-1.5 rounded-[3px] cursor-pointer text-small ${index === active ? 'bg-[var(--accent-soft)] text-[var(--ink)]' : 'text-[var(--ink)]'}`}>
                <span className="w-10 h-10 shrink-0 rounded-[3px] overflow-hidden border border-[var(--line)] bg-[var(--panel-2)] flex items-center justify-center text-[var(--ink-3)]">
                  {image ? <img src={image} alt="" className="w-full h-full object-cover" />
                    : <Icon name="model" size={20} />}
                </span>
                <span className="min-w-0 flex-1 break-words">{displayName(m.name)}</span>
                <span className="shrink-0 text-caption font-semibold text-[var(--ink-3)] uppercase">{modelFileType(m)}</span>
              </li>;
            })}
          </ul>}
        </div>
      </div>
    </CatalogActionDialog>
  );
}
