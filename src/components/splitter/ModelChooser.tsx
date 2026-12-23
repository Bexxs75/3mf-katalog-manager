import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent as ReactPointerEvent } from 'react';
import { useFormatCount, useLanguage, useT } from '../../i18n/LanguageContext';
import { useUiDensity } from '../../hooks/UiDensityContext';
import { useDisplayPreference } from '../../hooks/useDisplayPreference';
import { useModelImages } from '../../hooks/useModelImages';
import { useWindowedRows } from '../../hooks/useWindowedRows';
import { displayName } from '../../lib/displayName';
import { modelFileType } from '../../lib/stlExport';
import { resolveDisplayImage } from '../../lib/resolveDisplayImage';
import {
  ALL_MODELS, CHOOSER_SORTS, LIST_WIDTH, NO_FOLDER, TREE_WIDTH, clampListWidth, clampTreeWidth, countByFolder, defaultExpanded, filterModels, folderPath,
  shortenMiddle, sortModels, startFolder, type ChooserPrefs, type ChooserSort,
} from '../../lib/modelChooser';
import type { Folder, ModelFile } from '../../types';
import { Icon } from '../Icon';
import { Select } from '../Select';
import { isSplittableType } from '../SplitModelButton';
import { ModelChooserPreview } from './ModelChooserPreview';
import { ModelChooserTree } from './ModelChooserTree';
import './modelChooser.css';

/** Below this width the folder column opens on demand; below this height name and facts shrink. */
export const NARROW_WIDTH = 860;
export const LOW_HEIGHT = 600;
export const ROW_HEIGHT = { compact: 58, comfort: 68 } as const;
/** Space above the first row. */
const ROWS_PAD = 4;

const SORT_LABEL = { name: 'sortName', modified: 'sortModified', imported: 'sortImported', size: 'sortSize', vol: 'sortVolume' } as const;
const DIRECTION_LABEL = {
  name: ['sortNameAsc', 'sortNameDesc'], modified: ['sortDateAsc', 'sortDateDesc'], imported: ['sortDateAsc', 'sortDateDesc'],
  size: ['sortSizeAsc', 'sortSizeDesc'], vol: ['sortVolumeAsc', 'sortVolumeDesc'],
} as const;

export interface ModelChooserProps {
  /** Every model of the catalog; the chooser offers those the splitter can read and mentions the others. */
  models: ModelFile[];
  folders: Folder[];
  /** The model the splitter has open. */
  currentId?: string | null;
  /** Read once, when the chooser appears. */
  prefs: ChooserPrefs;
  onPrefsChange: (prefs: ChooserPrefs) => void;
  /** May answer `missing` when the file turned out to be gone: the model is then not offered any more. */
  onPick: (model: { id: string; name: string }) => void | Promise<'missing' | void>;
  onClose: () => void;
  titleId?: string;
  /** The fallback dialog has no title bar of its own: the header then moves it and carries the close button. */
  onHeaderPointerDown?: (event: ReactPointerEvent<HTMLElement>) => void;
}

/**
 * Chooses the one model the splitter works on: folders on the left, the files beside them, a large preview on the
 * right. A click or the arrow keys only show a model; a double click, Enter or the main button takes it. Fills its
 * container, so the window and the fallback dialog share it.
 */
export function ModelChooser({ models: everything, folders, currentId, prefs: initialPrefs, onPrefsChange, onPick, onClose, titleId, onHeaderPointerDown }: ModelChooserProps) {
  const t = useT();
  const { language } = useLanguage();
  const count = useFormatCount();
  const { density } = useUiDensity();
  const { preference } = useDisplayPreference();
  const id = useId();
  const root = useRef<HTMLDivElement>(null);
  const searchField = useRef<HTMLInputElement>(null);
  const listBox = useRef<HTMLDivElement>(null);
  const folderButton = useRef<HTMLButtonElement>(null);
  const treeBox = useRef<HTMLElement>(null);

  // A model loaded in full has no `fileType`; its name tells the type then.
  const models = useMemo(() => everything.filter(model => isSplittableType(modelFileType(model))), [everything]);
  const [prefs, setPrefs] = useState<ChooserPrefs>(() => ({ ...initialPrefs, folder: startFolder(initialPrefs, folders, models.find(model => model.id === currentId)) }));
  const [expanded, setExpanded] = useState(() => defaultExpanded(folders, initialPrefs.expanded, prefs.folder));
  const change = (patch: Partial<ChooserPrefs>) => {
    const next = { ...prefs, ...patch };
    setPrefs(next);
    onPrefsChange(next);
  };
  // A folder that is removed while the chooser is open must not leave an empty list without a way out.
  const folder = prefs.folder === ALL_MODELS || prefs.folder === NO_FOLDER || folders.some(entry => entry.id === prefs.folder) ? prefs.folder : ALL_MODELS;
  const active = folders.find(entry => entry.id === folder);
  const hasSubfolders = !!active && folders.some(entry => entry.parentId === active.id);

  const [query, setQuery] = useState('');
  const searching = query.trim() !== '';
  const counts = useMemo(() => countByFolder(models, folders), [models, folders]);
  const hits = useMemo(() => sortModels(filterModels(models, folders, { folder, subfolders: prefs.subfolders, query }), prefs.sort, prefs.ascending, searching, language),
    [models, folders, folder, prefs.subfolders, prefs.sort, prefs.ascending, query, searching, language]);
  const folderById = useMemo(() => new Map(folders.map(entry => [entry.id, entry])), [folders]);
  const placeOf = (model: ModelFile) => folderPath(model.folderId, folderById) ?? t('noFolderLabel');

  // The chosen model, or the first of the list when the choice is not in it: there is always something to look at.
  const [chosenId, setChosenId] = useState<string | null>(currentId ?? null);
  const selectedIndex = Math.max(0, hits.findIndex(model => model.id === chosenId));
  const selected = hits[selectedIndex] as ModelFile | undefined;
  const [missingFiles, setMissingFiles] = useState<ReadonlySet<string>>(new Set());
  const onFileState = useCallback((modelId: string, missing: boolean) => setMissingFiles(old => {
    if (old.has(modelId) === missing) return old;
    const next = new Set(old);
    if (missing) next.add(modelId); else next.delete(modelId);
    return next;
  }), []);
  const usable = !!selected && !missingFiles.has(selected.id);
  const pick = async (model: ModelFile) => {
    if (await onPick({ id: model.id, name: model.name }) === 'missing') onFileState(model.id, true);
  };
  const take = () => { if (usable) void pick(selected); };

  const beforeSearch = useRef<string | null>(null);
  const search = (next: string) => {
    // A search starts at its first hit, so Enter takes what stands on top; clearing it returns to the choice before.
    if (!searching && next.trim()) beforeSearch.current = selected?.id ?? null;
    if (next.trim()) setChosenId(null); else if (searching) setChosenId(beforeSearch.current);
    setQuery(next);
  };
  const clearSearch = () => { search(''); searchField.current?.focus(); };

  const [box, setBox] = useState({ width: 0, height: 0 });
  const [laidOut, setLaidOut] = useState(false);
  useLayoutEffect(() => {
    const element = root.current;
    if (!element) return;
    const list = listBox.current;
    const read = () => {
      setBox(old => old.width === element.clientWidth && old.height === element.clientHeight ? old : { width: element.clientWidth, height: element.clientHeight });
      setLaidOut(!!list?.clientHeight);
    };
    read();
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(read);
    observer?.observe(element);
    if (list) observer?.observe(list);
    return () => observer?.disconnect();
  }, []);
  const narrow = box.width > 0 && box.width < NARROW_WIDTH;
  const low = box.height > 0 && box.height < LOW_HEIGHT;
  // Remembered columns must leave the preview its room in a smaller window.
  const columnLimit = box.width ? box.width * 0.4 : Infinity;
  const treeWidth = Math.min(prefs.treeWidth, columnLimit);
  const listWidth = Math.min(prefs.listWidth, columnLimit);
  const compactView = low || (box.width > 0 && box.width - (narrow ? 248 : treeWidth + listWidth) < 540);

  const [treeOpen, setTreeOpen] = useState(false);
  const treeShown = !narrow || treeOpen;
  useEffect(() => { if (!narrow) setTreeOpen(false); }, [narrow]);
  useEffect(() => {
    if (!treeOpen) return;
    treeBox.current?.querySelector<HTMLElement>('[role="treeitem"][tabindex="0"]')?.focus();
    const outside = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!treeBox.current?.contains(target) && !folderButton.current?.contains(target)) setTreeOpen(false);
    };
    document.addEventListener('pointerdown', outside);
    return () => document.removeEventListener('pointerdown', outside);
  }, [treeOpen]);
  const closeTree = () => { setTreeOpen(false); folderButton.current?.focus(); };
  const pickFolder = (next: string) => {
    if (searching) { setQuery(''); setChosenId(beforeSearch.current); }
    if (listBox.current) listBox.current.scrollTop = 0;
    change({ folder: next });
    if (narrow) closeTree();
  };
  const toggle = (folderId: string) => {
    const next = new Set(expanded);
    if (!next.delete(folderId)) next.add(folderId);
    setExpanded(next);
    change({ expanded: [...next] });
  };

  const rowHeight = ROW_HEIGHT[density];
  const { startIndex, endIndex } = useWindowedRows({ containerRef: listBox, itemCount: hits.length, columns: 1, rowHeight, overscan: 3, offsetTop: ROWS_PAD });
  const visible = hits.slice(startIndex, endIndex);
  const images = useModelImages(visible.map(model => model.id));
  // A new window can render before the list has a height; the choice can only be brought into view once it has one.
  // Otherwise only a new choice or a new list moves the view: a user who scrolls away from the choice stays there.
  useLayoutEffect(() => {
    const element = listBox.current;
    if (!element || !hits.length) return;
    const top = selectedIndex * rowHeight;
    if (top < element.scrollTop) element.scrollTop = top;
    else if (element.clientHeight && top + rowHeight + 2 * ROWS_PAD > element.scrollTop + element.clientHeight) element.scrollTop = top + rowHeight + 2 * ROWS_PAD - element.clientHeight;
  }, [selectedIndex, hits, rowHeight, laidOut]);

  const onListKey = (event: KeyboardEvent<HTMLElement>) => {
    if (event.nativeEvent.isComposing) return;
    const inField = event.target === searchField.current;
    const page = Math.max(1, Math.floor((listBox.current?.clientHeight ?? 0) / rowHeight) - 1);
    let next: number;
    switch (event.key) {
      case 'ArrowDown': next = selectedIndex + 1; break;
      case 'ArrowUp': next = selectedIndex - 1; break;
      case 'PageDown': next = selectedIndex + page; break;
      case 'PageUp': next = selectedIndex - page; break;
      // Without Ctrl these belong to the text in the field.
      case 'Home': if (inField && !event.ctrlKey) return; next = 0; break;
      case 'End': if (inField && !event.ctrlKey) return; next = hits.length - 1; break;
      case 'Enter': event.preventDefault(); take(); return;
      default: return;
    }
    event.preventDefault();
    const target = hits[Math.max(0, Math.min(hits.length - 1, next))];
    if (target) setChosenId(target.id);
  };

  const showPlace = searching || folder === ALL_MODELS || (hasSubfolders && prefs.subfolders);
  const listPixels = narrow ? 248 : listWidth;
  const nameLength = Math.max(16, Math.floor((listPixels - 114) / (density === 'comfort' ? 6.8 : 5.9)) * (showPlace ? 1 : 2) - (showPlace ? 0 : 3));
  const optionId = (index: number) => `${id}-option-${index}`;
  const activeOption = selected && selectedIndex >= startIndex && selectedIndex < endIndex ? optionId(selectedIndex) : undefined;
  const folderName = active ? displayName(active.name) : t(folder === NO_FOLDER ? 'noFolderLabel' : 'allModelsLabel');

  const showAll = () => { pickFolder(ALL_MODELS); searchField.current?.focus(); };
  const others = useMemo(() => hits.length || searching ? 0
    : filterModels(everything, folders, { folder, subfolders: prefs.subfolders, query: '' }).length, [hits.length, searching, everything, folders, folder, prefs.subfolders]);
  const nothing = !models.length ? <><b>{t('mcCatalogEmptyTitle')}</b><span>{t('mcCatalogEmptyText')}</span></>
    : searching ? <><b>{t('mcNoHitTitle')}</b><span>{t('mcNoHitText').replace('{query}', () => displayName(query.trim()))}</span>
      <button type="button" className="mc-button" onClick={clearSearch}>{t('mcClearSearch')}</button></>
    : <><b>{t(active?.missing ? 'mcMissingTitle' : 'mcEmptyTitle')}</b>
      <span>{active?.missing ? t('mcMissingText') : others ? count(t('mcEmptyOther'), others) : t(hasSubfolders && !prefs.subfolders ? 'mcEmptySubfolders' : 'mcEmptyText')}</span>
      <button type="button" className="mc-button" onClick={showAll}>{t('mcShowAll')}</button></>;

  return (
    <div ref={root} className={`mc ${narrow ? 'mc-narrow' : ''} ${low ? 'mc-low' : ''} ${searching ? 'mc-searching' : ''}`}
      style={{ '--mc-tree': `${treeWidth}px`, '--mc-list': `${listWidth}px` } as CSSProperties}>
      <header className="mc-head" onPointerDown={onHeaderPointerDown}>
        <h2 id={titleId}>{t('splitterAreaPick')}</h2>
        <div className="mc-search">
          <Icon name="search" size={16} />
          <input ref={searchField} data-initial-focus type="search" spellCheck={false} autoCorrect="off" autoCapitalize="off" autoComplete="off" value={query}
            onChange={event => search(event.target.value)} onKeyDown={onListKey}
            role="combobox" aria-expanded aria-controls={`${id}-list`} aria-autocomplete="list" aria-activedescendant={activeOption}
            aria-label={t('splitterAreaSearch')} placeholder={t('splitterAreaSearch')} />
        </div>
        {onHeaderPointerDown && <button type="button" className="mc-close" aria-label={t('splitterClose')} onClick={onClose}><Icon name="close" size={14} /></button>}
      </header>
      <div className="mc-body">
        {treeShown && <nav ref={treeBox} className="mc-tree" aria-label={t('mcFolders')}
          onKeyDown={event => { if (event.key === 'Escape' && treeOpen) { event.preventDefault(); event.stopPropagation(); closeTree(); } }}>
          <ModelChooserTree folders={folders} counts={counts} selected={folder} expanded={expanded} onToggle={toggle} onSelect={pickFolder} />
          {!narrow && <ColumnResizer label={t('mcTreeWidth')} width={treeWidth} limits={TREE_WIDTH} clamp={clampTreeWidth} onChange={treeWidth => change({ treeWidth })} />}
        </nav>}
        <div className="mc-list">
          <div className="mc-list-head">
            <div className="mc-list-title">
              {narrow
                ? <button ref={folderButton} type="button" className="mc-folder-button" aria-haspopup="tree" aria-expanded={treeOpen}
                  aria-label={t('mcFolderButton').replace('{name}', () => folderName)} onClick={() => setTreeOpen(open => !open)}>
                  <Icon name="folder" size={15} /><span>{folderName}</span><Icon name="chevron" size={14} />
                </button>
                : <b title={searching ? undefined : active ? folderPath(active.id, folderById) ?? undefined : folderName}>{searching ? t('mcHitsTitle') : folderName}</b>}
              <span aria-live="polite">{count(t(searching ? 'mcHits' : 'splitterPickCount'), hits.length)}</span>
            </div>
            <div className="mc-order">
              <Select aria-label={t('sortLabel')} value={prefs.sort} onValueChange={value => change({ sort: value as ChooserSort, ascending: value === 'name' })}>
                {CHOOSER_SORTS.map(sort => <option key={sort} value={sort}>{t(SORT_LABEL[sort])}</option>)}
              </Select>
              <button type="button" onClick={() => change({ ascending: !prefs.ascending })}>{t(DIRECTION_LABEL[prefs.sort][prefs.ascending ? 0 : 1])}</button>
            </div>
            {hasSubfolders && !searching && <label className="mc-subfolders">
              <input type="checkbox" checked={prefs.subfolders} onChange={event => change({ subfolders: event.target.checked })} />{t('subfoldersToggle')}
            </label>}
          </div>
          {/* Always the same element: the hook that windows the rows watches it from the start. */}
          <div ref={listBox} id={`${id}-list`} className="mc-rows" data-chooser-list {...(hits.length
            ? { role: 'listbox', 'aria-label': t('mcModels'), 'aria-activedescendant': activeOption, tabIndex: 0, onKeyDown: onListKey } : {})}>
            {hits.length === 0 ? <div className="mc-note">{nothing}</div>
              : <div role="presentation" style={{ position: 'relative', height: hits.length * rowHeight + 2 * ROWS_PAD }}>
                {visible.map((model, offset) => {
                  const index = startIndex + offset;
                  const image = resolveDisplayImage(model, preference, images.get(model.id));
                  const name = displayName(model.name);
                  return <div key={model.id} id={optionId(index)} role="option" aria-selected={index === selectedIndex} aria-label={name} aria-setsize={hits.length} aria-posinset={index + 1}
                    title={name} className={`mc-row ${showPlace ? 'mc-row-place' : ''}`} style={{ top: index * rowHeight + ROWS_PAD, height: rowHeight - 2 }}
                    onClick={() => setChosenId(model.id)} onDoubleClick={() => { if (!missingFiles.has(model.id)) void pick(model); }}>
                    <span className="mc-thumb">{image ? <img src={image} alt="" /> : <Icon name="model" size={20} />}</span>
                    <span className="mc-row-text">
                      <span className="mc-row-name"><Marked text={shortenMiddle(name, nameLength)} query={query.trim()} /></span>
                      {showPlace && <span className="mc-row-folder">{placeOf(model)}</span>}
                    </span>
                    <span className="mc-row-type">{modelFileType(model)}</span>
                  </div>;
                })}
              </div>}
          </div>
          {!narrow && <ColumnResizer label={t('mcListWidth')} width={listWidth} limits={LIST_WIDTH} clamp={clampListWidth} onChange={listWidth => change({ listWidth })} />}
        </div>
        <div className="mc-preview">
          {selected
            ? <ModelChooserPreview model={selected} folder={placeOf(selected)} view={prefs.view} compact={compactView} onViewChange={view => change({ view })} onFileState={onFileState} />
            : <div className="mc-note mc-view"><Icon name="model" size={56} strokeWidth={1.2} /><b>{t('mcNoPreviewTitle')}</b><span>{t('mcNoPreviewText')}</span></div>}
        </div>
      </div>
      <footer className="mc-foot">
        <p id={`${id}-chosen`} role={selected && !usable ? 'status' : undefined} title={selected && displayName(selected.name)}>
          {!selected ? t('mcNone') : usable ? displayName(selected.name) : t('mcFileMissing')}
        </p>
        <button type="button" className="mc-button" onClick={onClose}>{t('cancel')}</button>
        <button type="button" className="mc-button mc-button-main" disabled={!usable} aria-describedby={`${id}-chosen`} onClick={take}>{t('mcApply')}</button>
      </footer>
    </div>
  );
}

/** The part of the name the search found. */
function Marked({ text, query }: { text: string; query: string }) {
  const at = query ? text.toLowerCase().indexOf(query.toLowerCase()) : -1;
  if (at < 0) return <>{text}</>;
  return <>{text.slice(0, at)}<mark>{text.slice(at, at + query.length)}</mark>{text.slice(at + query.length)}</>;
}

function ColumnResizer({ label, width, limits, clamp, onChange }: {
  label: string; width: number; limits: { min: number; max: number; standard: number }; clamp: (width: number) => number; onChange: (width: number) => void;
}) {
  const drag = useRef<{ pointer: number; x: number; width: number } | null>(null);
  const end = useCallback(() => { drag.current = null; }, []);
  return <div role="separator" aria-orientation="vertical" aria-label={label} title={label} tabIndex={0} className="mc-resizer"
    aria-valuenow={Math.round(width)} aria-valuemin={limits.min} aria-valuemax={limits.max}
    onDoubleClick={() => onChange(limits.standard)}
    onKeyDown={event => {
      const step = event.key === 'ArrowLeft' ? -16 : event.key === 'ArrowRight' ? 16 : 0;
      if (!step) return;
      event.preventDefault();
      onChange(clamp(width + step));
    }}
    onPointerDown={event => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.currentTarget.focus();
      event.currentTarget.setPointerCapture(event.pointerId);
      drag.current = { pointer: event.pointerId, x: event.clientX, width };
    }}
    onPointerMove={event => { const start = drag.current; if (start?.pointer === event.pointerId) onChange(clamp(start.width + event.clientX - start.x)); }}
    onPointerUp={end} onPointerCancel={end} onLostPointerCapture={end} />;
}
