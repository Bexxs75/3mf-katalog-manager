import { TagEditDialog } from './TagEditDialog';
import { CatalogSurfaceMenu, isContextMenuKey, navigateMenu } from './CatalogSurfaceMenu';
import { isReadOnly } from '../lib/readOnly';
import { canManageFiles, useCanManageFiles, useCanEditMetadata } from '../lib/webSession';
import { useImportLock } from '../hooks/ImportLockContext';
import type { useFolderExpansion } from '../hooks/useFolderExpansion';
import { SIDEBAR_MIN, SIDEBAR_MAX, SIDEBAR_STEP } from '../hooks/useSidebarWidth';
import { ContextMenu } from './ContextMenu';
import { CatalogActionDialog, catalogActionButton } from './CatalogActionDialog';
import { messageOf } from '../lib/errors';
import { folderNameProblem, folderNameProblemText } from '../lib/folderName';
import { Icon } from './Icon';
import { TagDot } from './TagDot';
import { useEffect, useId, useRef, useState } from 'react';
import type { Folder, TagCount, ModelFile, Collection, FilamentCheck, FolderTrashResult } from '../types';
import { useLanguage, useT, useFormatCount } from '../i18n/LanguageContext';
import { SEARCH_INPUT_ID } from '../hooks/useKeyboardShortcuts';
import { FolderTree } from './FolderTree';
import { sortTagsForDisplay, shortTagLabel, tagLabel, tagMatches } from '../lib/autoTags';
import { ToolsSection } from './ToolsSection';
import type { ToolCounts, ToolView } from '../lib/toolViews';
import type { AppError } from '../lib/errors';

interface Props {
  catalogKey?: string | null;
  createFolderRequest?: number;
  onRenameTag?: (source: string, name: string) => Promise<number>;
  onMergeTags?: (source: string, target: string) => Promise<number>;
  onDeleteTag?: (tag: string) => Promise<void>;
  expansion: ReturnType<typeof useFolderExpansion>;
  allFoldersCollapsed: boolean;
  onToggleAllFolders: () => void;
  width: number;
  setWidth: (width: number) => void;
  resetWidth: () => void;
  query: string;
  onQueryChange: (q: string) => void;
  queue: ModelFile[];
  onQueueReorder: (orderedIds: string[]) => void;
  onQueueRemove: (id: string) => void;
  onQueueSelect: (id: string) => void;
  queueFilament?: Map<string, FilamentCheck> | null;
  folders: Folder[];
  totalModelCount: number;
  onCatalogRemoved?: (fileIds?: string[]) => void;
  onFolderRenamed?: (info: { id: string; from: string; to: string; count: number }) => void;
  onFolderTrashed?: (result: FolderTrashResult) => void;
  activeFolderId: string;
  onFolderSelect: (id: string) => void;
  onCreateFolder: (parentId: string | null, name: string) => void;
  draggedFileId?: string | null;
  draggedFileFolderId?: string | null;
  draggedFileCount?: number;
  dragOverCollectionId?: string | null;
  onCollectionMouseEnter?: (id: string) => void;
  onCollectionMouseLeave?: (id: string) => void;
  dragOverFolderId?: string | null;
  draggedFolderId?: string | null;
  onFolderMouseEnter?: (id: string) => void;
  onFolderMouseLeave?: (id: string) => void;
  onDragFolderStart?: (id: string) => void;
  tags: TagCount[];
  activeTag: string | null;
  onTagSelect: (label: string | null) => void;
  collections: Collection[];
  activeCollection: string | null;
  collectionsGalleryOpen: boolean;
  onSelectCollection: (id: string) => void;
  onOpenCollectionsGallery: () => void;
  onCreateCollection: (name: string) => void;
  onRenameCollection: (id: string, name: string) => void | Promise<void>;
  onDeleteCollection: (id: string) => void | Promise<void>;
  toolView: ToolView | null;
  onToolViewChange: (v: ToolView | null) => void;
  toolCounts: ToolCounts;
  onOpenCleanup: () => void;
  cleanupScanning: boolean;
  cleanupError: AppError | null;
  bundleSuggestionCount?: number;
  onOpenBundleSuggestions?: (returnTo: HTMLElement | null) => void;
}

export function Sidebar({
  catalogKey, createFolderRequest = 0, onDeleteTag, onRenameTag, onMergeTags,
  expansion,
  allFoldersCollapsed,
  onToggleAllFolders,
  width,
  setWidth,
  resetWidth,
  query,
  onQueryChange,
  queue,
  onQueueReorder,
  onQueueRemove,
  onQueueSelect,
  queueFilament,
  folders,
  totalModelCount,
  onCatalogRemoved,
  onFolderRenamed,
  onFolderTrashed,
  activeFolderId,
  onFolderSelect,
  onCreateFolder,
  draggedFileId = null,
  draggedFileFolderId = null,
  draggedFileCount = 1,
  dragOverCollectionId = null,
  onCollectionMouseEnter,
  onCollectionMouseLeave,
  dragOverFolderId = null,
  draggedFolderId = null,
  onFolderMouseEnter,
  onFolderMouseLeave,
  onDragFolderStart,
  tags,
  activeTag,
  onTagSelect,
  collections,
  activeCollection,
  collectionsGalleryOpen,
  onSelectCollection,
  onOpenCollectionsGallery,
  onCreateCollection,
  onRenameCollection,
  onDeleteCollection,
  toolView,
  onToolViewChange,
  toolCounts,
  onOpenCleanup,
  cleanupScanning,
  cleanupError,
  bundleSuggestionCount,
  onOpenBundleSuggestions,
}: Props) {
  const canEdit = useCanEditMetadata();
  const canManage = useCanManageFiles();
  const canCreateFolder = canManage && (!isReadOnly() || folders.some(folder => folder.id === activeFolderId));
  const { jobActive, lockProps } = useImportLock();
  const [collectionMenu, setCollectionMenu] = useState<{ collection: Collection; x: number; y: number } | null>(null);
  const [deletingCollection, setDeletingCollection] = useState<Collection | null>(null);
  const [renamingCollection, setRenamingCollection] = useState<Collection | null>(null);
  const [renameDraft, setRenameDraft] = useState('');
  const [collectionError, setCollectionError] = useState<string | null>(null);
  const [collectionBusy, setCollectionBusy] = useState(false);
  const [tagMenu, setTagMenu] = useState<{ label: string; x: number; y: number } | null>(null);
  const [editingTag, setEditingTag] = useState<{ source: string; mode: 'rename' | 'merge' } | null>(null);
  const [deletingTag, setDeletingTag] = useState<string | null>(null);
  const [tagBusy, setTagBusy] = useState(false);
  const [tagError, setTagError] = useState<string | null>(null);
  const tagTrigger = useRef<HTMLElement | null>(null);
  const tagsHeading = useRef<HTMLButtonElement>(null);
  const closeTagDialog = () => {
    if (tagBusy) return;
    if (!tagTrigger.current?.isConnected) tagTrigger.current = tagsHeading.current;
    setDeletingTag(null);
  };
  const collectionTrigger = useRef<HTMLElement | null>(null);
  const collectionsHeading = useRef<HTMLSpanElement>(null);
  const renameInput = useRef<HTMLInputElement>(null);
  useEffect(() => { if (renamingCollection) renameInput.current?.focus(); }, [renamingCollection]);
  const closeCollectionDialog = () => { if (!collectionBusy) { setDeletingCollection(null); setCollectionError(null); } };
  const submitCollectionRename = async () => {
    if (jobActive || collectionBusy || !renamingCollection) return;
    const name = renameDraft.trim();
    if (!name || name === renamingCollection.name) {
      setRenamingCollection(null); collectionTrigger.current?.focus(); return;
    }
    setCollectionBusy(true); setCollectionError(null);
    try { await onRenameCollection(renamingCollection.id, name); setRenamingCollection(null); collectionTrigger.current?.focus(); }
    catch (error) { setCollectionError(messageOf(error)); }
    finally { setCollectionBusy(false); }
  };

  const t = useT();
  const formatCount = useFormatCount();
  const [dragging, setDragging] = useState(false);
  const stopDrag = useRef<(() => void) | null>(null);
  useEffect(() => () => stopDrag.current?.(), []);
  const toggleLabel = t(allFoldersCollapsed ? 'expandAllFolders' : 'collapseAllFolders');
  const { language } = useLanguage();
  const [tagQuery, setTagQuery] = useState('');
  useEffect(() => setTagQuery(''), [catalogKey]);
  const [showSingleTags, setShowSingleTags] = useState(false);
  const hiddenSingleCount = tags.filter(tag => tag.count === 1 && tag.label !== activeTag).length;
  const visibleTags = sortTagsForDisplay(tags, language).filter(tag => tagQuery.trim()
    ? tagMatches(tag.label, tagQuery.trim(), language)
    : tag.count >= 2 || tag.label === activeTag || (showSingleTags && tag.count === 1));
  const [tagsCollapsed, setTagsCollapsed] = useState(true);
  const [creatingFolder, setCreatingFolder] = useState(false);
  const [folderNameDraft, setFolderNameDraft] = useState('');
  useEffect(() => { if (createFolderRequest) { setCreatingFolder(true); setFolderNameDraft(''); } }, [createFolderRequest]);
  const folderProblemId = useId();
  const folderInput = useRef<HTMLInputElement>(null);
  // The dialog opens when Enter is released: opened on key down, the same key press would reach its focused button and close it again.
  const folderEnterPending = useRef(false);
  // A problem shown only as a small line is easy to miss, so Enter also opens a dialog in the middle of the screen.
  const [folderErrorDialog, setFolderErrorDialog] = useState<string | null>(null);
  // Check what is actually sent: a trailing space is trimmed on submit, so it is not an error while typing.
  const folderDraftTrimmed = folderNameDraft.trim();
  const folderProblem = folderDraftTrimmed ? folderNameProblem(folderDraftTrimmed) : null;
  const [creatingCollection, setCreatingCollection] = useState(false);
  const [collectionNameDraft, setCollectionNameDraft] = useState('');

  const submitCreateCollection = () => {
    const value = collectionNameDraft.trim();
    if (value) onCreateCollection(value);
    setCollectionNameDraft('');
    setCreatingCollection(false);
  };

  // Inline input instead of window.prompt. The folder is created below the
  // active folder, at the root for "All models".
  const submitCreateFolder = (explicit = false) => {
    if (jobActive || !canManageFiles() || !canCreateFolder) return;
    if (folderProblem) {
      if (explicit) setFolderErrorDialog(folderNameProblemText(folderProblem, t));
      return;
    }
    const value = folderNameDraft.trim();
    if (value) onCreateFolder(activeFolderId === 'all' ? null : activeFolderId, value);
    setFolderNameDraft('');
    setCreatingFolder(false);
  };

  return (
    <aside style={{ width }} className="relative flex-none flex flex-col min-h-0 bg-[var(--panel)] border-r border-[var(--line)]">
      <div
        role="separator" aria-orientation="vertical" aria-label={t('sidebarResizeHandle')}
        aria-valuemin={SIDEBAR_MIN} aria-valuemax={SIDEBAR_MAX} aria-valuenow={width} tabIndex={0}
        className={`group absolute top-0 bottom-0 -right-1 w-2 z-30 cursor-col-resize outline-none ${dragging ? 'is-dragging' : ''}`}
        onDoubleClick={resetWidth}
        onKeyDown={(event) => {
          const next = { ArrowLeft: width - SIDEBAR_STEP, ArrowRight: width + SIDEBAR_STEP,
            Home: SIDEBAR_MIN, End: SIDEBAR_MAX }[event.key];
          if (next === undefined) return;
          event.preventDefault();
          event.stopPropagation();
          setWidth(next);
        }}
        onMouseDown={(event) => {
          if (event.button !== 0) return;
          event.preventDefault();
          event.currentTarget.focus();
          stopDrag.current?.();
          const startX = event.clientX;
          const startWidth = width;
          const previousSelect = document.body.style.userSelect;
          const move = (moveEvent: MouseEvent) => setWidth(startWidth + moveEvent.clientX - startX);
          const stop = () => {
            window.removeEventListener('mousemove', move);
            window.removeEventListener('mouseup', stop);
            window.removeEventListener('blur', stop);
            document.body.style.userSelect = previousSelect;
            stopDrag.current = null;
            setDragging(false);
          };
          stopDrag.current = stop;
          document.body.style.userSelect = 'none';
          setDragging(true);
          window.addEventListener('mousemove', move);
          window.addEventListener('mouseup', stop);
          window.addEventListener('blur', stop);
        }}
      >
        <span className="absolute inset-y-0 left-[3px] w-0.5 bg-[var(--accent)] opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100 group-[.is-dragging]:opacity-100" />
      </div>
      <div className="p-3 pb-2.5 border-b border-[var(--line)]">
        <div className="flex items-center gap-1.5 h-8 px-2.5 rounded-[3px] border border-[var(--line)] focus-within:border-[var(--accent)] bg-[var(--panel-2)]">
          <span className="font-medium tabular-nums text-small text-[var(--ink-3)]"><Icon name="search" size={14} /></span>
          <input
            id={SEARCH_INPUT_ID}
            spellCheck={false} autoCorrect="off" autoCapitalize="off"
            onKeyDown={event => {
              if (event.key !== 'Escape') return;
              event.preventDefault(); event.stopPropagation();
              document.querySelector<HTMLElement>('[data-catalog-main]')?.focus();
            }}
            value={query}
            onChange={(e) => onQueryChange(e.target.value)}
            placeholder={t('searchPlaceholder')}
            className="flex-1 min-w-0 border-0 outline-none bg-transparent text-[var(--ink)] text-[length:var(--font-size-body)]"
          />
        </div>
      </div>

      <div className="flex-1 overflow-y-auto px-2 py-3">
        <div className="group relative flex items-center gap-1 px-1.5 pb-2">
          <span className="inline-flex items-center gap-1.5 ui-label text-[var(--ink-3)]">
            <Icon name="folder" size={16} />
            {t('foldersHeading')}
          </span>
          {/* Only the info symbol shows this tip; over the toggle button next to it the button's own title would otherwise appear on top of it. */}
          <span className="group/info grid place-items-center text-[var(--ink-3)] cursor-default">
            <Icon name="info" size={16} />
            <span className="pointer-events-none absolute top-[20px] right-0 z-20 w-[200px] rounded-[8px] bg-[var(--ink)] px-2.5 py-2 text-caption font-sans font-medium leading-[1.4] text-[var(--bg)] opacity-0 -translate-y-0.5 transition-opacity transition-transform group-hover/info:opacity-100 group-hover/info:translate-y-0">
              {t('foldersInfoTooltip')}
            </span>
          </span>
          <button type="button" aria-label={toggleLabel} title={toggleLabel} onClick={onToggleAllFolders}
            className="ml-auto shrink-0 w-[22px] h-[22px] grid place-items-center rounded-[3px] text-[var(--ink-3)] hover:text-[var(--ink)] hover:bg-[var(--panel-2)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]">
            <Icon name={allFoldersCollapsed ? 'expand-all' : 'collapse-all'} size={16} />
          </button>
        </div>
        <FolderTree
          expansion={expansion}
          folders={folders}
          totalModelCount={totalModelCount}
          activeFolderId={activeFolderId}
          onSelect={onFolderSelect}
          onRemoved={onCatalogRemoved}
          onRenamed={onFolderRenamed}
          onTrashed={onFolderTrashed}
          draggedFileId={draggedFileId}
          draggedFileFolderId={draggedFileFolderId}
          draggedFileCount={draggedFileCount}
          dragOverFolderId={dragOverFolderId}
          draggedFolderId={draggedFolderId}
          onFolderMouseEnter={onFolderMouseEnter}
          onFolderMouseLeave={onFolderMouseLeave}
          onDragFolderStart={jobActive ? undefined : onDragFolderStart}
        />
        {creatingFolder && canCreateFolder ? (
          <div className="flex flex-col gap-1.5 px-1.5 pt-1 pb-1">
            <input
              aria-invalid={folderProblem ? true : undefined}
              aria-describedby={folderProblem ? folderProblemId : undefined}
              spellCheck={false} autoCorrect="off" autoCapitalize="off"
              value={folderNameDraft}
              {...lockProps}
              onChange={(e) => setFolderNameDraft(e.target.value)}
              ref={folderInput}
              onKeyUp={(e) => {
                if (e.key === 'Enter' && folderEnterPending.current) { folderEnterPending.current = false; submitCreateFolder(true); }
              }}
              onBlur={() => { folderEnterPending.current = false; submitCreateFolder(); }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  folderEnterPending.current = !jobActive && !e.nativeEvent.isComposing;
                }
                if (e.key === 'Escape') {
                  setCreatingFolder(false);
                  setFolderNameDraft('');
                }
              }}
              autoFocus
              placeholder={t('newFolderPlaceholder')}
              className="min-w-0 h-6 px-1.5 rounded-[3px] border border-[var(--line-strong)] bg-transparent text-[var(--ink)] outline-none text-caption"
            />
            {folderProblem && (
              <p id={folderProblemId} role="alert" className="text-caption text-[var(--ink-3)]">
                {folderNameProblemText(folderProblem, t)}
              </p>
            )}
          </div>
        ) : (
          <>{canCreateFolder && <button type="button" {...lockProps}
            onClick={() => {
              setCreatingFolder(true);
              setFolderNameDraft('');
            }}
            className="flex items-center h-7 px-1.5 rounded-[3px] border border-dashed border-[var(--line-strong)] cursor-pointer font-medium tabular-nums text-caption text-[var(--ink-3)] hover:border-[var(--accent)] hover:text-[var(--accent)]"
           aria-label={t('createFolderLabel')}>
            <Icon name="plus" size={14} /> {t('createFolderLabel').replace(/^\+\s*/, '')}
          </button>}</>
        )}

        <div className="flex items-center justify-between px-1.5 pt-[18px] pb-2">
          <span ref={collectionsHeading} tabIndex={-1} className="inline-flex items-center gap-1.5 ui-label text-[var(--ink-3)]">
            <Icon name="layers" size={16} />
            {t('collectionsTab')}
          </span>
          <button type="button"
            onClick={onOpenCollectionsGallery}
            className="font-medium tabular-nums text-caption text-[var(--accent)] cursor-pointer hover:underline"
          >
            {t('viewAllCollectionsLabel')}
          </button>
        </div>
        {collections.map((c) => (
          <div key={c.id} className="relative">
          <button type="button"
            tabIndex={renamingCollection?.id === c.id ? -1 : 0}
            aria-label={c.name}
            onMouseEnter={() => onCollectionMouseEnter?.(c.id)}
            onMouseLeave={() => onCollectionMouseLeave?.(c.id)}
            onClick={() => { if (renamingCollection?.id !== c.id) onSelectCollection(c.id); }}
            onContextMenu={(event) => {
              event.preventDefault();
              if (!canEdit || renamingCollection) return;
              event.currentTarget.focus(); collectionTrigger.current = event.currentTarget;
              setCollectionMenu({ collection: c, x: event.clientX, y: event.clientY });
            }}
            onKeyDown={(event) => {
              if (event.target !== event.currentTarget) return;
              if (canEdit && (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10'))) {
                event.preventDefault(); event.stopPropagation(); event.currentTarget.focus(); collectionTrigger.current = event.currentTarget;
                const bounds = event.currentTarget.getBoundingClientRect();
                setCollectionMenu({ collection: c, x: bounds.left, y: bounds.bottom });
              } else if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); onSelectCollection(c.id); }
            }}
            className={`w-full text-left flex items-center gap-2 h-7 px-1.5 rounded-[3px] cursor-pointer text-[length:var(--font-size-item)] border ${
              draggedFileId && dragOverCollectionId === c.id
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] shadow-[0_0_0_2px_var(--accent-soft)]'
                : draggedFileId ? 'border-dashed border-[var(--line-strong)]' : 'border-transparent'
            } ${
              (draggedFileId && dragOverCollectionId === c.id) || (!collectionsGalleryOpen && activeCollection === c.id)
                ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-semibold hover:text-[var(--ink)]'
                : 'text-[var(--ink-2)] hover:text-[var(--ink)]'
            }`}
          >
            <span className="flex-1 overflow-hidden text-ellipsis whitespace-nowrap">{c.name}</span>
            <span className="font-medium tabular-nums text-caption text-[var(--ink-3)]">{c.modelCount}</span>
          </button>
          {renamingCollection?.id === c.id && <div className="absolute inset-0 flex items-center gap-2 px-1.5 bg-[var(--panel)]"><input ref={renameInput} aria-label={t('renameCollectionAria')}
              spellCheck={false} autoCorrect="off" autoCapitalize="off"
              value={renameDraft} onChange={event => setRenameDraft(event.target.value)} disabled={collectionBusy || jobActive}
              onClick={event => event.stopPropagation()}
              onKeyDown={event => {
                if (event.key === 'Enter') { event.preventDefault(); void submitCollectionRename(); }
                if (event.key === 'Escape') { event.stopPropagation(); if (!collectionBusy) { setRenamingCollection(null); setCollectionError(null); collectionTrigger.current?.focus(); } }
              }} className="flex-1 min-w-0 h-6 px-1.5 rounded-[3px] border border-[var(--line-strong)] bg-transparent text-[var(--ink)] text-caption" />
            <span className="font-medium tabular-nums text-caption text-[var(--ink-3)]">{c.modelCount}</span>
          </div>}
          </div>
        ))}
        {creatingCollection ? (
          <div className="flex items-center gap-1.5 px-1.5 pt-1 pb-1">
            <input
              spellCheck={false} autoCorrect="off" autoCapitalize="off"
              value={collectionNameDraft}
              onChange={(e) => setCollectionNameDraft(e.target.value)}
              onBlur={submitCreateCollection}
              onKeyDown={(e) => {
                if (e.key === 'Enter') submitCreateCollection();
                if (e.key === 'Escape') {
                  setCreatingCollection(false);
                  setCollectionNameDraft('');
                }
              }}
              autoFocus
              placeholder={t('newCollectionPlaceholder')}
              className="flex-1 min-w-0 h-6 px-1.5 rounded-[3px] border border-[var(--line-strong)] bg-transparent text-[var(--ink)] outline-none text-caption"
            />
          </div>
        ) : (
          <>{canEdit && <button type="button"
            onClick={() => {
              setCreatingCollection(true);
              setCollectionNameDraft('');
            }}
            className="flex items-center h-7 px-1.5 rounded-[3px] border border-dashed border-[var(--line-strong)] cursor-pointer font-medium tabular-nums text-caption text-[var(--ink-3)] hover:border-[var(--accent)] hover:text-[var(--accent)]"
          >
            {t('createCollectionLabel')}
          </button>}</>
        )}

        <button type="button" ref={tagsHeading} aria-expanded={!tagsCollapsed}
          onClick={() => setTagsCollapsed((c) => !c)}
          className="w-full hover:bg-[var(--panel-2)] hover:text-[var(--ink)] flex items-center justify-between px-1.5 pt-[18px] pb-2 cursor-pointer"
        >
          <span className="inline-flex items-center gap-1.5 ui-label text-[var(--ink-3)]">
            <Icon name="tag" size={16} />
            {t('tagsHeading')}
          </span>
          <span className="font-medium tabular-nums text-[length:var(--font-size-label)] leading-none text-[var(--ink-3)]">
            <Icon name="chevron" size={14} className={tagsCollapsed  ? '' : 'rotate-180'} />
          </span>
        </button>
        {!tagsCollapsed && (
          <div className="px-1.5 pb-1">
            <div className="flex items-center h-[26px] mb-2 rounded border border-[var(--line)] bg-[var(--panel-2)] focus-within:border-[var(--accent)]">
              <input spellCheck={false} autoCorrect="off" autoCapitalize="off" value={tagQuery} onChange={event => setTagQuery(event.target.value)}
                placeholder={t('tagSearchPlaceholder')} aria-label={t('tagSearchPlaceholder')}
                className="w-full min-w-0 bg-transparent px-2 text-small outline-none"
                onKeyDown={event => {
                  if (event.key === 'Escape') { event.stopPropagation(); setTagQuery(''); }
                  if (event.key === 'Enter' && visibleTags[0]) { event.preventDefault(); onTagSelect(visibleTags[0].label); }
                }} />
              {tagQuery && <button aria-label={`${t('tagSearchPlaceholder')} ${t('delete')}`} onClick={() => setTagQuery('')}
                className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] px-1 text-[var(--ink-3)]"><Icon name="close" size={14} /></button>}
            </div>
            {visibleTags.length === 0 && tagQuery.trim() && <p className="text-small text-[var(--ink-3)]">{t('tagSearchEmpty')}</p>}
            <div className="flex min-w-0 flex-wrap gap-1.5">
            {visibleTags.map((tag) => (
              <button
                key={tag.label}
                aria-haspopup="menu"
                onContextMenu={event => {
                  event.preventDefault(); event.stopPropagation(); event.currentTarget.focus(); tagTrigger.current = event.currentTarget;
                  setTagMenu({ label: tag.label, x: event.clientX, y: event.clientY });
                }}
                onKeyDown={event => {
                  if (!isContextMenuKey(event)) return;
                  event.preventDefault(); event.stopPropagation(); event.currentTarget.focus(); tagTrigger.current = event.currentTarget;
                  const bounds = event.currentTarget.getBoundingClientRect();
                  setTagMenu({ label: tag.label, x: bounds.left, y: bounds.bottom });
                }}
                title={`#${tagLabel(tag.label, language)}`}
                onClick={() => onTagSelect(activeTag === tag.label ? null : tag.label)}
                className={`inline-flex max-w-full min-w-0 items-center gap-1.5 h-6 px-2 rounded-full border cursor-pointer font-medium tabular-nums text-caption ${
                  activeTag === tag.label
                    ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)] hover:text-[var(--ink)]'
                    : 'border-[var(--line)] bg-[var(--panel-2)] text-[var(--ink-2)] hover:text-[var(--ink)]'
                }`}
              >
                <TagDot hue={tag.colorHue} />
                <span className="truncate">{shortTagLabel(`#${tagLabel(tag.label, language)}`)}</span>
                <span className="flex-none text-[var(--ink-3)]">{tag.count}</span>
              </button>
            ))}
            </div>
            {hiddenSingleCount > 0 && !tagQuery.trim() && (
              <button type="button" aria-expanded={showSingleTags} onClick={() => setShowSingleTags(show => !show)}
                className="mt-2 text-left font-medium tabular-nums text-[length:var(--font-size-meta)] text-[var(--ink-2)] hover:text-[var(--ink)] cursor-pointer">
                {showSingleTags ? t('tagsHideSingles') : formatCount(t('tagsShowSingles'), hiddenSingleCount)}
              </button>
            )}
          </div>
        )}

        <ToolsSection
          queue={queue}
          onQueueReorder={onQueueReorder}
          onQueueRemove={onQueueRemove}
          onQueueSelect={onQueueSelect}
          queueFilament={queueFilament}
          toolView={toolView}
          onToolViewChange={onToolViewChange}
          counts={toolCounts}
          onOpenCleanup={onOpenCleanup}
          cleanupScanning={cleanupScanning}
          cleanupError={cleanupError}
          bundleSuggestionCount={bundleSuggestionCount}
          onOpenBundleSuggestions={onOpenBundleSuggestions}
        />
      </div>
      {collectionError && !deletingCollection && <p role="alert" className="px-3 text-[var(--crit)]">{collectionError}</p>}
      {tagMenu && <CatalogSurfaceMenu x={tagMenu.x} y={tagMenu.y} label={tagLabel(tagMenu.label, language)} onClose={() => setTagMenu(null)} entries={[
        { label: t('tagMenuFilter'), action: () => onTagSelect(tagMenu.label) },
        ...(canEdit && onRenameTag ? [{ label: t('tagMenuRename'), disabled: jobActive,
          action: () => setEditingTag({ source: tagMenu.label, mode: 'rename' }) }] : []),
        ...(canEdit && onMergeTags ? [{ label: t('tagMenuMerge'), disabled: jobActive,
          action: () => setEditingTag({ source: tagMenu.label, mode: 'merge' }) }] : []),
        ...(canEdit && onDeleteTag ? [{ label: t('tagMenuDelete'), danger: true, disabled: jobActive,
          action: () => { setTagError(null); setDeletingTag(tagMenu.label); } }] : []),
      ]} />}
      {editingTag && <TagEditDialog source={editingTag.source} mode={editingTag.mode} tags={tags}
        returnFocus={tagTrigger} onClose={() => setEditingTag(null)}
        onSubmit={editingTag.mode === 'rename' ? onRenameTag! : onMergeTags!}
        onDone={target => {
          if (activeTag === editingTag.source) onTagSelect(target);
          tagTrigger.current = tagsHeading.current;
          setEditingTag(null);
        }} />}
      {deletingTag !== null && <CatalogActionDialog title={t('tagDeleteQuestion').replace('{tag}', tagLabel(deletingTag, language))}
        returnFocus={tagTrigger} busy={tagBusy} onClose={closeTagDialog}>
        <p>{t('tagDeleteHint')}</p>
        {tagError && <p role="alert">{tagError}</p>}
        <div className="flex justify-end gap-2">
          <button data-initial-focus className={catalogActionButton} disabled={tagBusy} onClick={closeTagDialog}>{t('cancel')}</button>
          <button className={`${catalogActionButton} !text-[var(--crit)]`} disabled={tagBusy || jobActive || !canEdit} onClick={async () => {
            if (!onDeleteTag || tagBusy || jobActive || !canEdit) return;
            setTagBusy(true); setTagError(null);
            try { await onDeleteTag(deletingTag); if (activeTag === deletingTag) onTagSelect(null); tagTrigger.current = tagsHeading.current; setDeletingTag(null); }
            catch (error) { setTagError(messageOf(error)); }
            finally { setTagBusy(false); }
          }}>{t('delete')}</button>
        </div>
      </CatalogActionDialog>}
      {collectionMenu && <div role="menu" aria-label={collectionMenu.collection.name} onKeyDown={event => {
        navigateMenu(event); if (event.key === 'Tab') setCollectionMenu(null);
      }}><ContextMenu x={collectionMenu.x} y={collectionMenu.y} onClose={() => setCollectionMenu(null)}
        collectionActions={{
          onRename: () => { if (jobActive) return; setCollectionError(null); setRenameDraft(collectionMenu.collection.name); setRenamingCollection(collectionMenu.collection); setCollectionMenu(null); },
          onDelete: () => { if (jobActive) return; setCollectionError(null); setDeletingCollection(collectionMenu.collection); setCollectionMenu(null); },
        }} /></div>}
      {folderErrorDialog && <CatalogActionDialog title={t('newFolderErrorTitle')} returnFocus={folderInput} onClose={() => setFolderErrorDialog(null)}>
        <p role="alert" className="text-body">{folderErrorDialog}</p>
        <div className="flex justify-end">
          <button data-initial-focus className={catalogActionButton} onClick={() => setFolderErrorDialog(null)}>{t('newFolderErrorClose')}</button>
        </div>
      </CatalogActionDialog>}
      {deletingCollection && <CatalogActionDialog title={t('deleteCollectionConfirmQuestion')} returnFocus={collectionTrigger} onClose={closeCollectionDialog}>
        {collectionError && <p role="alert">{collectionError}</p>}
        <div className="flex justify-end gap-2">
          <button data-initial-focus className={catalogActionButton} disabled={collectionBusy} onClick={closeCollectionDialog}>{t('cancel')}</button>
          <button className={catalogActionButton} {...lockProps} disabled={jobActive || collectionBusy} onClick={async () => {
            if (jobActive || collectionBusy) return;
            setCollectionBusy(true); setCollectionError(null);
            try {
              await onDeleteCollection(deletingCollection.id);
              collectionTrigger.current = collectionsHeading.current;
              setDeletingCollection(null);
            } catch (error) { setCollectionError(messageOf(error)); }
            finally { setCollectionBusy(false); }
          }}>{t('delete')}</button>
        </div>
      </CatalogActionDialog>}
    </aside>
  );
}
