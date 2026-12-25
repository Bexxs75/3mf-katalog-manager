import { useId, useRef, useState, type KeyboardEvent, type MouseEvent } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { clickSelect, emptySelection, selectAll, selectedIndexes, type ListSelection } from '../../lib/listSelection';
import { CatalogSurfaceMenu, isContextMenuKey } from '../CatalogSurfaceMenu';
import { catalogActionButton } from '../CatalogActionDialog';
import { Icon } from '../Icon';

export interface SavedPart {
  /** Catalog id of the saved file. */
  id: string;
  label: string;
}

interface Props {
  parts: SavedPart[];
  /** Hands the catalog ids to the slicer (one start where the slicer takes them). */
  onOpen: (fileIds: string[]) => void;
}

/**
 * The parts that were saved to the catalog, to open them together in the slicer. Click chooses one,
 * Ctrl/Cmd+click adds or removes one, Shift+click chooses a range, Ctrl/Cmd+A chooses all; with nothing
 * chosen the button opens all parts. Only ids leave here: the backend resolves the files.
 */
export function SavedPartsList({ parts, onOpen }: Props) {
  const t = useT();
  const id = useId();
  const [selection, setSelection] = useState<ListSelection>(emptySelection);
  const [active, setActive] = useState(0);
  const [menu, setMenu] = useState<{ x: number; y: number; ctrlIndex?: number } | null>(null);
  const items = useRef<(HTMLLIElement | null)[]>([]);
  const chosen = selectedIndexes(selection);
  const open = () => onOpen((chosen.length ? chosen : parts.map((_, index) => index)).map(index => parts[index].id));
  const openLabel = t(chosen.length ? 'openSelectionInSlicer' : 'splitOpenAllInSlicer');

  const focusItem = (index: number) => { setActive(index); items.current[index]?.focus(); };
  const click = (index: number, event: MouseEvent) => {
    // WebKit can deliver a trailing Ctrl+click after opening the context menu.
    if (event.ctrlKey && menu?.ctrlIndex === index) {
      setMenu({ x: menu.x, y: menu.y });
      return;
    }
    setMenu(null);
    setActive(index);
    setSelection(previous => clickSelect(previous, index, { additive: event.ctrlKey || event.metaKey, range: event.shiftKey }));
  };
  const move = (to: number, event: KeyboardEvent) => {
    const index = Math.max(0, Math.min(parts.length - 1, to));
    event.preventDefault();
    focusItem(index);
    // Shift+arrow extends the range like Shift+click; a plain arrow only moves the focus.
    if (event.shiftKey) setSelection(previous => clickSelect(previous, index, { additive: false, range: true }));
  };
  const onKeyDown = (event: KeyboardEvent<HTMLUListElement>) => {
    if (event.defaultPrevented || event.altKey) return;
    const modifier = event.ctrlKey || event.metaKey;
    if (modifier && event.key.toLowerCase() === 'a') { event.preventDefault(); setSelection(selectAll(parts.length)); return; }
    if (event.key === 'ArrowDown') move(active + 1, event);
    else if (event.key === 'ArrowUp') move(active - 1, event);
    else if (event.key === 'Home') move(0, event);
    else if (event.key === 'End') move(parts.length - 1, event);
    else if (event.key === ' ') { event.preventDefault(); setSelection(previous => clickSelect(previous, active, { additive: true, range: false })); }
    else if (event.key === 'Escape' && chosen.length) { event.preventDefault(); event.stopPropagation(); setSelection(emptySelection); }
    else if (isContextMenuKey(event)) {
      event.preventDefault();
      const box = items.current[active]?.getBoundingClientRect();
      setMenu({ x: box?.left ?? 0, y: box?.bottom ?? 0 });
    }
  };
  const contextMenu = (index: number, event: MouseEvent) => {
    event.preventDefault();
    setActive(index);
    // Like a file manager: a right click on a part outside the selection chooses just that part.
    if (!selection.selected.has(index)) setSelection({ selected: new Set([index]), anchor: index });
    setMenu({ x: event.clientX, y: event.clientY, ctrlIndex: event.ctrlKey ? index : undefined });
  };

  return (
    <section aria-labelledby={`${id}-title`} className="space-y-2">
      <h4 id={`${id}-title`} className="m-0 text-body font-semibold">
        {t('splitSavedPartsTitle')} <span role="status" className="text-caption font-normal text-[var(--ink-2)] tabular-nums">· {t('splitSavedPartsCount').replace('{0}', String(chosen.length)).replace('{1}', String(parts.length))}</span>
      </h4>
      <p id={`${id}-hint`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitSavedPartsHint')}</p>
      <ul role="listbox" aria-multiselectable="true" aria-labelledby={`${id}-title`} aria-describedby={`${id}-hint`} onKeyDown={onKeyDown} onMouseDown={() => setMenu(null)}
        className="m-0 p-0 list-none rounded-[4px] border border-[var(--line)] divide-y divide-[var(--line)]">
        {parts.map((part, index) => {
          const on = selection.selected.has(index);
          return (
            <li key={part.id} ref={node => { items.current[index] = node; }} role="option" aria-selected={on} tabIndex={active === index ? 0 : -1}
              onClick={event => click(index, event)} onContextMenu={event => contextMenu(index, event)} onFocus={() => setActive(index)}
              className={`flex items-center gap-2 px-2 py-1.5 min-h-9 text-small cursor-pointer select-none ${on ? 'bg-[var(--accent-soft)] font-semibold' : 'bg-[var(--panel)]'} focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]`}>
              <span aria-hidden="true" className="w-4 shrink-0 grid place-items-center">{on && <Icon name="check" size={14} />}</span>
              <span className="min-w-0 flex-1 break-words">{part.label}</span>
              {on && <span className="text-caption text-[var(--ink-2)]">{t('splitPartSelectedState')}</span>}
            </li>
          );
        })}
      </ul>
      <button type="button" className={catalogActionButton} onClick={open}>{openLabel}</button>
      {menu && <CatalogSurfaceMenu x={menu.x} y={menu.y} label={t('splitSavedPartsMenu')} onClose={() => setMenu(null)}
        entries={[{ label: openLabel, action: open }]} />}
    </section>
  );
}
