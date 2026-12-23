import { useEffect, useRef, type KeyboardEvent, type Ref } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { displayName } from '../../lib/displayName';
import { ALL_MODELS, NO_FOLDER, folderPath, treeRows } from '../../lib/modelChooser';
import type { Folder } from '../../types';
import { Icon } from '../Icon';
import { useNumberFormat } from './useFormat';

interface Props {
  folders: Folder[];
  counts: ReadonlyMap<string, number>;
  selected: string;
  expanded: ReadonlySet<string>;
  onToggle: (folderId: string) => void;
  onSelect: (folderId: string) => void;
  rowsRef?: Ref<HTMLDivElement>;
}

/** Up to five levels move in by a full step; deeper ones by less, so that names stay readable. */
const indent = (depth: number) => 6 + Math.min(depth, 4) * 14 + Math.max(0, depth - 4) * 6;

/**
 * The folders of the catalog, for choosing only. The catalog's own `FolderTree` renames, moves and removes
 * folders, none of which belongs into a window that may not change anything.
 */
export function ModelChooserTree({ folders, counts, selected, expanded, onToggle, onSelect, rowsRef }: Props) {
  const t = useT();
  const num = useNumberFormat();
  const root = useRef<HTMLDivElement | null>(null);
  const folderRows = treeRows(folders, expanded).map(row => ({
    id: row.folder.id, name: displayName(row.folder.name), depth: row.depth, expandable: row.expandable, open: row.open, parentId: row.parentId, missing: !!row.folder.missing,
    title: `${folderPath(row.folder.id, folders) ?? ''}${row.folder.missing ? ` (${t('folderMissingOnDisk')})` : ''}`,
  }));
  const plain = (id: string, name: string) => ({ id, name, depth: 0, expandable: false, open: false, parentId: null, missing: false, title: name });
  const rows = [plain(ALL_MODELS, t('allModelsLabel')), ...folderRows, ...(counts.get(NO_FOLDER) ? [plain(NO_FOLDER, t('noFolderLabel'))] : [])];
  // One row takes the Tab key: the chosen one, or the first while the chosen one is folded away.
  const tabStop = rows.some(row => row.id === selected) ? selected : ALL_MODELS;

  // The chosen folder is in view when the column appears.
  useEffect(() => { root.current?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest' }); }, []);

  const focusRow = (id: string | null | undefined) => { if (id) root.current?.querySelector<HTMLElement>(`[data-chooser-folder="${CSS.escape(id)}"]`)?.focus(); };
  const onKeyDown = (event: KeyboardEvent, at: number) => {
    const row = rows[at];
    switch (event.key) {
      case 'ArrowDown': focusRow(rows[at + 1]?.id); break;
      case 'ArrowUp': focusRow(rows[at - 1]?.id); break;
      case 'Home': focusRow(rows[0].id); break;
      case 'End': focusRow(rows[rows.length - 1].id); break;
      case 'ArrowRight': if (row.expandable && !row.open) onToggle(row.id); else if (row.open) focusRow(rows[at + 1]?.id); break;
      case 'ArrowLeft': if (row.open) onToggle(row.id); else focusRow(row.parentId); break;
      case 'Enter': case ' ': onSelect(row.id); break;
      default: return;
    }
    event.preventDefault();
    event.stopPropagation();
  };

  return <div role="tree" aria-label={t('mcFolders')} className="mc-tree-rows"
    ref={node => { root.current = node; if (typeof rowsRef === 'function') rowsRef(node); else if (rowsRef) rowsRef.current = node; }}>
    {rows.map((row, at) => {
      const count = counts.get(row.id) ?? 0;
      return <div key={row.id} role="treeitem" data-chooser-folder={row.id} aria-level={row.depth + 1} aria-selected={row.id === selected}
        aria-expanded={row.expandable ? row.open : undefined} tabIndex={row.id === tabStop ? 0 : -1} title={row.title}
        className={`mc-folder ${count ? '' : 'mc-folder-empty'} ${row.id === NO_FOLDER ? 'mc-folder-apart' : ''}`} style={{ paddingLeft: indent(row.depth) }}
        onClick={() => onSelect(row.id)} onKeyDown={event => onKeyDown(event, at)}>
        <span className="mc-twist" data-chooser-twist={row.expandable ? row.id : undefined}
          onClick={row.expandable ? event => { event.stopPropagation(); onToggle(row.id); } : undefined}>
          {row.expandable && <Icon name="chevron" size={14} className={row.open ? '' : '-rotate-90'} />}
        </span>
        {row.missing && <span className="flex shrink-0 text-[var(--warn)]"><Icon name="warning" size={14} /><span className="sr-only">{t('folderMissingOnDisk')}</span></span>}
        <span className="mc-folder-name">{row.name}</span>
        <span className="mc-folder-count">{num(count)}</span>
      </div>;
    })}
  </div>;
}
