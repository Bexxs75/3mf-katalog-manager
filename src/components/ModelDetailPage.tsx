import { NativeDragHandle } from './NativeDragHandle';
import { usePrintTechnology } from '../hooks/PrintTechnologyContext';
import { showsKind } from '../lib/printTechnology';
import { WebFileActions } from './WebFileActions';
import { WebRemoveFromCatalogButton } from './WebRemoveFromCatalogButton';
import { readPrintLogPhoto } from '../lib/printLogPhoto';
import { reportMetadataError } from '../lib/metadataErrors';
import { useCanEditMetadata } from '../lib/webSession';
import { DownloadFileButton } from './DownloadFileButton';
import { isReadOnly } from '../lib/readOnly';
import { displayName } from '../lib/displayName';
import { LicenseEditor } from './LicenseEditor';
import { CreatorEditor } from './CreatorEditor';
import { CatalogWebButton } from './CatalogWebButton';
import { ExternalLink } from './ExternalLink';
import { useRuntimeEnvironment } from '../hooks/useRuntimeEnvironment';
import { RevealFileButton } from './RevealFileButton';
import { SaveAsStlButton } from './SaveAsStlButton';
import { SplitModelButton } from './SplitModelButton';
import { SplitAiButton } from './SplitAiButton';
import { WebSlicerMenu } from './WebSlicerMenu';
import { useImageUpload } from '../hooks/useImageUpload';
import { ImageUploadError } from './ImageUploadError';
import { ImageUploadButton } from './ImageUploadButton';
import { useModelImages } from '../hooks/useModelImages';
import { useImportLock } from '../hooks/ImportLockContext';
import { useEffect, useRef, useState } from 'react';
import { useFileCollections } from '../hooks/useFileCollections';
import { CollectionChipsRow } from './CollectionChipsRow';
import { CatalogActionDialog, catalogActionButton } from './CatalogActionDialog';
import { Icon } from './Icon';
import { useDetailNavigation, type DetailDirection } from '../hooks/useDetailNavigation';
import { TagDot } from './TagDot';
import { TagInput } from './TagInput';
import { TagRemoveButton } from './TagRemoveButton';
import { AutoTagBlockStatus } from './AutoTagBlockStatus';
import { useAutoTagBlock } from '../hooks/useAutoTagBlock';
import { invoke } from '../lib/transport';
import type { Bundle, ModelFile, SlicerConfig, Collection, Printer } from '../types';
import { useT, useLanguage } from '../i18n/LanguageContext';
import { buildMetaRows } from '../lib/modelMetadata';
import { SourcePlatformRows } from './SourcePlatformRows';
import { isSafeHttpUrl } from '../lib/safeUrl';
import { sourceHost } from '../lib/sourceHost';
import { SlicedPreview } from './SlicedPreview';
import { isSlicedOutput } from '../lib/fileKind';
import { ModelPreview } from './ModelPreview';
import { resolveDisplayImage } from '../lib/resolveDisplayImage';
import type { DisplayPreference } from '../hooks/useDisplayPreference';
import { useEditableSourceUrl } from '../hooks/useEditableSourceUrl';
import { useOpenSourceUrl } from '../hooks/useOpenSourceUrl';
import { formatAppError } from '../lib/errorMessage';
import { usePrintLog } from '../hooks/usePrintLog';
import { useFilamentCheck } from '../hooks/useFilamentCheck';
import { formatPrice } from '../i18n/format';
import { shortTagLabel, tagLabel } from '../lib/autoTags';
import { FilamentCheckSection } from './FilamentCheckSection';
import type { AppError } from '../lib/errors';
import { ErrorText } from '../diagnostics/ErrorText';
import { CompanionSection } from './CompanionSection';
import { CompanionWebSection } from './CompanionWebSection';
import { BuildPlateFit } from './BuildPlateFit';
import { FilamentUsageMissing } from './FilamentUsageMissing';
import { isFilamentUsageMissing } from '../lib/filamentUsageHelp';
import { isWeightUnknown, showsPrintData } from '../lib/printData';
import { PrintDataCard } from './PrintDataCard';
import { BundleSelectionProvider } from './BundleSelection';
import { BundleBar, BundleDetailSection } from './BundleDetail';
import type { BundleViewActions } from './BundlePanel';
import type { PanelMember } from '../lib/bundlePanel';

interface Props {
  allTags: string[];
  /** Color hue per tag label, so tag chips show the same dot as in the sidebar. */
  tagHues?: Record<string, number>;
  model: ModelFile;
  onClose: () => void;
  onNavigate?: (direction: DetailDirection) => void;
  hasPrevious: boolean;
  hasNext: boolean;
  position?: { index: number; total: number };
  onAddTag: (tag: string) => void;
  onRemoveTag: (tag: string) => void;
  onDelete: () => void;
  onTogglePrintStatus: () => void;
  onToggleFavorite: () => void;
  onToggleQueue: () => void;
  onUploadImage: (file?: File) => void | Promise<void>;
  onSnapshotCaptured: (base64: string) => void;
  onSetLicense?: (ids: string[], license: string | null) => Promise<void>;
  onSetCreator?: (ids: string[], creator: string | null) => Promise<void>;
  onSetSourceUrl: (fileId: string, url: string | null) => void;
  onOpenInSlicer: () => void;
  onRemoveFromCatalog?: () => Promise<void>;
  onRescanMetadata: () => void;
  onAddToCollection: (collectionId: string) => void;
  collections: Collection[];
  /** Opens a collection the model belongs to; without it the chips are not shown. */
  onOpenCollection?: (collectionId: string) => void;
  /** Printers of the Printer Manager, for the "print bed" section (those with a build volume). */
  printers?: Printer[];
  slicers: SlicerConfig[];
  slicerError: AppError | null;
  rescanError: AppError | null;
  rescanSuccess: boolean;
  displayPreference: DisplayPreference;
  /** The bundle this file belongs to, with its living members; the page then shows the switch or parts list. */
  bundleView?: { bundle: Bundle; members: PanelMember[]; onOpenMember: (fileId: string) => void; actions: BundleViewActions } | null;
}

export function ModelDetailPage({
  model,
  allTags,
  tagHues,
  onClose,
  onNavigate,
  hasPrevious,
  hasNext,
  position,
  onAddTag,
  onRemoveTag,
  onDelete,
  onTogglePrintStatus,
  onToggleFavorite,
  onToggleQueue,
  onUploadImage,
  onSnapshotCaptured,
  onSetSourceUrl,
  onSetLicense,
  onSetCreator,
  onOpenInSlicer,
  onRemoveFromCatalog,
  onRescanMetadata,
  onAddToCollection,
  collections,
  onOpenCollection,
  printers = [],
  slicers,
  slicerError,
  rescanError,
  rescanSuccess,
  displayPreference,
  bundleView,
}: Props) {
  const canEdit = useCanEditMetadata();
  const [pendingNavigation, setPendingNavigationState] = useState<DetailDirection | 'close' | null>(null);
  // A collection chip asked to leave the page: remembered while the question about unsaved text is open.
  const [pendingCollection, setPendingCollection] = useState<string | null>(null);
  const setPendingNavigation = (next: DetailDirection | 'close' | null) => {
    setPendingNavigationState(next);
    if (next === null) setPendingCollection(null);
  };
  const navigationTrigger = useRef<HTMLButtonElement | null>(null);
  const pageRef = useRef<HTMLDivElement>(null);
  const { lockProps } = useImportLock();
  const [confirmDelete, setConfirmDelete] = useState(false);
  const autoTagBlock = useAutoTagBlock(!canEdit ? null : model, onRemoveTag, onAddTag);
  const deleteTriggerRef = useRef<HTMLButtonElement>(null);
  const cancelDeleteRef = useRef<HTMLButtonElement>(null);
  const deleteTriggerFocusPending = useRef(false);
  // The trigger button is swapped for the confirmation, so focus would be lost
  // without moving it explicitly: to Cancel when asking, back to Delete when cancelled.
  useEffect(() => {
    if (confirmDelete) cancelDeleteRef.current?.focus();
    else if (deleteTriggerFocusPending.current) {
      deleteTriggerFocusPending.current = false;
      deleteTriggerRef.current?.focus();
    }
  }, [confirmDelete]);
  // Focus is not trapped in the question, so Escape can arrive from any button
  // on the page. A capture listener on window runs before the page-level
  // Escape handler (which would close the whole detail page) and keeps it from
  // running. An open modal dialog keeps priority, as in that handler.
  useEffect(() => {
    if (!confirmDelete) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      if (document.querySelector('[role="dialog"][aria-modal="true"]')) return;
      event.stopPropagation();
      setConfirmDelete(false);
      deleteTriggerFocusPending.current = true;
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [confirmDelete]);
  const { container } = useRuntimeEnvironment();
  const t = useT();
  const imageUpload = useImageUpload(model?.id, onUploadImage);
  const sliced = isSlicedOutput(model);
  const { language } = useLanguage();
  const [addToCollectionMenuOpen, setAddToCollectionMenuOpen] = useState(false);
  const memberCollections = useFileCollections(model?.id, collections);
  const {
    editing: editingSource,
    draft: sourceDraft,
    setDraft: setSourceDraft,
    startEditing: startEditingSource,
    handleKeyDown: handleSourceKeyDown,
    handleBlur: handleSourceBlur,
  } = useEditableSourceUrl(model, onSetSourceUrl);
  const source = useOpenSourceUrl(model.sourceUrl);
  const images = useModelImages([model.id]);
  const resolvedImage = resolveDisplayImage(model, displayPreference, images.get(model.id));
  const [showCustomImage, setShowCustomImage] = useState(
    // A full 3MF parse always counts the build items, even for an empty build.
    () => displayPreference === 'thumbnail' || (import.meta.env.VITE_TARGET === 'web'
      && model.objectCount === null && !!model.contentHash
      && (model.fileType === '3mf' || (!model.fileType && /\.3mf$/i.test(model.path)))),
  );

  const rows = buildMetaRows(model, t, language);
  // Lengths without a weight (Cura) leave nothing to compare with the spools.
  const weightKnown = model.sliceInfo !== null && !isWeightUnknown(model.sliceInfo);
  // The spool check and the cost estimate mean nothing to someone who only prints resin.
  const showsFilament = showsKind(usePrintTechnology().technology, 'filament');
  const filamentCheck = useFilamentCheck(
    weightKnown ? [model.id] : [],
    JSON.stringify(model.sliceInfo ?? null),
  );

  const {
    entries: printLogEntries,
    error: printLogError,
    addEntry: addPrintLogEntry,
    deleteEntry: deletePrintLogEntry,
  } = usePrintLog(model.id);
  const [showPrintLogForm, setShowPrintLogForm] = useState(false);
  const [printLogDate, setPrintLogDate] = useState(() => new Date().toISOString().slice(0, 10));
  const [printLogNote, setPrintLogNote] = useState('');
  const [printLogPhoto, setPrintLogPhoto] = useState<string | null>(null);

  const [licenseDirty, setLicenseDirty] = useState(false);
  const [creatorDirty, setCreatorDirty] = useState(false);
  const isEditing = () => licenseDirty || creatorDirty || editingSource || showPrintLogForm ||
    Array.from(pageRef.current?.querySelectorAll<HTMLInputElement>('input:not([data-license-draft]):not([data-creator-draft])') ?? [])
      .some(input => input.value.trim() !== '');
  const navigate = (direction: DetailDirection) => {
    if ((direction === 'previous' ? hasPrevious : hasNext)) onNavigate?.(direction);
  };
  useDetailNavigation(onNavigate ? navigate : undefined, isEditing);
  // Every way out of the page (back button, Escape, the tag field's Escape) asks before it drops unsaved text.
  const requestClose = (trigger?: HTMLElement | null) => {
    if (isEditing()) {
      navigationTrigger.current = (trigger ?? document.activeElement) as HTMLButtonElement | null;
      setPendingNavigation('close');
    } else onClose();
  };
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || pendingNavigation !== null || confirmDelete) return;
      if (document.querySelector('[role="dialog"][aria-modal="true"]')) return;
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) return;
      if (!isEditing()) return;
      // Runs before the app's Escape handler, which would close the page and lose the text.
      event.stopPropagation();
      requestClose();
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  });
  // A collection chip leaves the page like the back button does: unsaved text is asked about first.
  const openCollection = (id: string) => {
    if (!onOpenCollection) return;
    if (isEditing()) {
      navigationTrigger.current = document.activeElement as HTMLButtonElement | null;
      setPendingCollection(id);
      setPendingNavigation('close');
    } else onOpenCollection(id);
  };
  const navigateByButton = (direction: DetailDirection, trigger: HTMLButtonElement) => {
    if (isEditing()) {
      navigationTrigger.current = trigger;
      setPendingNavigation(direction);
    } else navigate(direction);
  };
  const navigationButtonClass = 'relative flex-none w-[42px] h-[42px] rounded-[10px] border border-transparent grid place-items-center cursor-pointer text-[var(--ink-3)] hover:text-[var(--ink)] hover:bg-[var(--panel-2)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] disabled:opacity-40 disabled:cursor-default';

  const submitPrintLogEntry = () => {
    if (!canEdit) return;
    addPrintLogEntry(new Date(printLogDate).toISOString(), printLogNote.trim() || null, printLogPhoto)
      .then(() => {
        setShowPrintLogForm(false);
        setPrintLogNote('');
        setPrintLogPhoto(null);
        setPrintLogDate(new Date().toISOString().slice(0, 10));
      })
      .catch((e) => { console.error('[print-log] adding failed:', e); reportMetadataError(e); });
  };

  const pickPrintLogPhoto = () => {
    if (isReadOnly()) return;
    invoke<string | null>('pick_and_read_image').then((base64) => {
      if (base64) setPrintLogPhoto(base64);
    });
  };

  return (
    <div ref={pageRef} className="flex-1 min-w-0 overflow-y-auto [scrollbar-gutter:stable] p-6 flex flex-col gap-6 max-w-[1600px] w-full mx-auto">
      {pendingNavigation !== null && <CatalogActionDialog title={t(pendingNavigation === 'close' ? 'detailDiscardEditsClose' : 'detailDiscardEdits')} returnFocus={navigationTrigger} onClose={() => setPendingNavigation(null)}>
        <div className="flex justify-end gap-2">
          <button data-initial-focus className={catalogActionButton} onClick={() => setPendingNavigation(null)}>{t('detailKeepEditing')}</button>
          <button className={catalogActionButton} onClick={() => { const direction = pendingNavigation; const collection = pendingCollection; setPendingNavigation(null); if (collection !== null) onOpenCollection?.(collection); else if (direction === 'close') onClose(); else navigate(direction); }}>{t(pendingNavigation === 'close' ? 'detailDiscardAndClose' : 'detailDiscardAndGo')}</button>
        </div>
      </CatalogActionDialog>}
      <header className="flex items-start gap-4">
        <button
          onClick={event => requestClose(event.currentTarget)}
          title={t('backToCatalog')}
          className="flex-none w-11 h-11 rounded-md border border-[var(--line)] bg-[var(--panel)] text-[var(--ink-2)] grid place-items-center hover:border-[var(--line-strong)] hover:text-[var(--ink)]"
        >
          <svg viewBox="0 0 24 24" className="w-5 h-5" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
            <path d="M19 12H5M11 18l-6-6 6-6" />
          </svg>
        </button>
        <button className={navigationButtonClass} aria-label={t('detailPrevious')} title={t('detailPrevious')}
          disabled={!hasPrevious || !onNavigate} onMouseDown={event => event.preventDefault()}
          onClick={event => navigateByButton('previous', event.currentTarget)}><Icon name="previous" /></button>
        {position && <span className="font-medium tabular-nums text-small text-[var(--ink-3)] self-center whitespace-nowrap">
          {t('detailPosition').replace('{index}', String(position.index)).replace('{total}', String(position.total))}
        </span>}
        <button className={navigationButtonClass} aria-label={t('detailNext')} title={t('detailNext')}
          disabled={!hasNext || !onNavigate} onMouseDown={event => event.preventDefault()}
          onClick={event => navigateByButton('next', event.currentTarget)}><Icon name="next" /></button>
        <h1 className="flex-1 min-w-0 text-[1.5rem] font-semibold leading-tight break-words">
          {displayName(model.name)}
        </h1>
        <NativeDragHandle model={model} />
      </header>

      <BundleSelectionProvider bundleId={bundleView?.bundle.id}>
      {bundleView && <BundleBar bundle={bundleView.bundle} members={bundleView.members} currentId={model.id} onOpenMember={bundleView.onOpenMember} onOpenInSlicer={bundleView.actions.onOpenInSlicer} />}

      <div className="flex gap-7 flex-wrap items-start">
        <div className="flex-1 min-w-[320px]">
          <div data-detail-viewer tabIndex={0}
            onPointerDown={event => {
              if (event.target === event.currentTarget || event.target instanceof HTMLCanvasElement) event.currentTarget.focus();
            }}
            className="relative rounded-[10px] border border-[var(--line)] bg-[var(--plate)] overflow-hidden">
            {sliced ? (
              <SlicedPreview model={model} surfaceClassName="aspect-[4/3]" />
            ) : showCustomImage && resolvedImage ? (
              <img src={resolvedImage} alt={displayName(model.name)} className="aspect-[4/3] w-full object-contain" />
            ) : (
              <ModelPreview surfaceClassName="aspect-[4/3]"
                model={model}
                needsSnapshot={import.meta.env.VITE_TARGET !== 'web' && !(model.hasRenderSnapshot ?? !!model.renderSnapshotImage)}
                onSnapshotCaptured={onSnapshotCaptured}
                onOpenInSlicer={slicers.length ? onOpenInSlicer : undefined}
                onRemoveFromCatalog={onRemoveFromCatalog}
                showRotationControls
              />
            )}
            {resolvedImage && !sliced && (
              <div className="absolute top-3 right-3 flex bg-[var(--panel-2)] border border-[var(--line)] rounded-full overflow-hidden font-medium tabular-nums text-caption">
                <button
                  data-detail-view-toggle
                  onClick={event => { setShowCustomImage(false); event.currentTarget.focus(); }}
                  className={`hover:bg-[var(--panel-2)] hover:text-[var(--ink)] px-3.5 py-1.5 ${!showCustomImage ? 'bg-[var(--accent)] text-[var(--accent-ink)] font-semibold' : 'text-[var(--ink-3)]'}`}
                >
                  {t('detailViewer3d')}
                </button>
                <button
                  data-detail-view-toggle
                  onClick={event => { setShowCustomImage(true); event.currentTarget.focus(); }}
                  className={`hover:bg-[var(--panel-2)] hover:text-[var(--ink)] px-3.5 py-1.5 ${showCustomImage ? 'bg-[var(--accent)] text-[var(--accent-ink)] font-semibold' : 'text-[var(--ink-3)]'}`}
                >
                  {t('detailViewerImage')}
                </button>
              </div>
            )}
          </div>
          <ImageUploadButton onUpload={imageUpload.uploadImage} className="mt-2 h-8 px-3 rounded-[3px] border border-[var(--line)] bg-[var(--panel)] text-[var(--ink-2)] text-small font-semibold hover:border-[var(--accent)] hover:text-[var(--accent)]" />
          <ImageUploadError error={imageUpload.error} onDismiss={imageUpload.dismiss} />
        </div>

        <div className="w-[540px] max-w-full flex-none min-w-0 flex flex-col gap-4">
          {bundleView && <BundleDetailSection bundle={bundleView.bundle} members={bundleView.members} currentId={model.id} onOpenMember={bundleView.onOpenMember} actions={bundleView.actions} displayPreference={displayPreference} />}
          <div className="rounded-[10px] border border-[var(--line)] bg-[var(--panel)] px-5 py-4">
            <LicenseEditor key={model.id} onDirtyChange={setLicenseDirty} value={model.license} onSave={onSetLicense ? value => onSetLicense([model.id], value) : undefined} />
            {rows.map((row) => (
              <div
                key={row.label}
                className="flex justify-between items-baseline gap-4 py-2 border-b border-[var(--line)] last:border-b-0 text-body"
              >
                <span className="text-[var(--ink-3)]">{row.label}</span>
                <span className="font-medium tabular-nums tabular-nums text-right">{row.value}</span>
              </div>
            ))}
            {onSetCreator && canEdit
              ? <div className="border-b border-[var(--line)]"><CreatorEditor key={model.id} onDirtyChange={setCreatorDirty} value={model.creator} onSave={value => onSetCreator([model.id], value)} /></div>
              : <div className="flex justify-between items-baseline gap-4 py-2 border-b border-[var(--line)] text-body">
                <span className="text-[var(--ink-3)]">{t('metaCreator')}</span>
                <span className="font-medium tabular-nums text-right">{model.creator ?? t('noValue')}</span>
              </div>}
            {onOpenCollection && <CollectionChipsRow collections={memberCollections} onOpen={openCollection} variant="page" />}
            <SourcePlatformRows model={model} variant="page" />
            <div className="flex justify-between items-baseline gap-4 py-2 text-body">
              <span className="text-[var(--ink-3)]">{t('metaSourceUrl')}</span>
              {editingSource ? (
                <input
                  autoFocus
                  value={sourceDraft}
                  onChange={(e) => setSourceDraft(e.target.value)}
                  onBlur={() => { if (pendingNavigation === null) handleSourceBlur(); }}
                  onKeyDown={handleSourceKeyDown}
                  placeholder={t('sourceUrlPlaceholder')}
                  className="flex-1 min-w-0 bg-[var(--panel-2)] border border-[var(--line-strong)] rounded px-2 py-1 text-body"
                />
              ) : model.sourceUrl ? (
                <span className="text-right">
                  {isSafeHttpUrl(model.sourceUrl) ? (
                    <ExternalLink url={model.sourceUrl} label={model.sourceUrl} title={model.sourceUrl} onOpen={source.open} className="underline decoration-[var(--line-strong)] underline-offset-2">
                      {sourceHost(model.sourceUrl) ?? model.sourceUrl}
                    </ExternalLink>
                  ) : (
                    // Not an http(s) value: plain text, never a clickable link.
                    <span className="text-[var(--ink-2)]">{model.sourceUrl}</span>
                  )}{' '}
                  <>{canEdit && <button aria-label={t('pmEdit')} onClick={startEditingSource} className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] text-[var(--ink-3)]"><Icon name="edit" size={14} /></button>}</>
                  {source.error && <span role="alert" className="block text-small text-[var(--crit)]">{formatAppError(t, source.error)}</span>}
                </span>
              ) : (
                <>{canEdit && <button onClick={startEditingSource} className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] text-[var(--ink-3)] underline decoration-dotted">
                  {t('sourceUrlPlaceholder')} <Icon name="edit" size={14} />
                </button>}</>
              )}
            </div>

            <div className="mt-4">
              <p className="ui-label text-[var(--ink-3)] mb-2">
                {t('hashtagsHeading')}
              </p>
              <div data-tag-list className="flex min-w-0 flex-wrap gap-1.5">
                {model.tags.map((tag) => (
                  <span key={tag} title={`#${tagLabel(tag, language)}`} className="inline-flex max-w-full min-w-0 items-center gap-1.5 font-medium tabular-nums text-small px-2.5 py-1 rounded-full bg-[var(--panel-2)] border border-[var(--line)] text-[var(--ink-2)]">
                    <TagDot hue={tagHues?.[tag]} />
                    <span className="whitespace-nowrap">{shortTagLabel(`#${tagLabel(tag, language)}`)}</span>
                    {canEdit && <TagRemoveButton tag={tag} autoTag={autoTagBlock.suggested.has(tag)} onRemove={() => onRemoveTag(tag)} onRemoveAndBlock={() => void autoTagBlock.removeAndBlock(tag)} className="flex-none hover:bg-[var(--panel-2)] hover:text-[var(--ink)] text-[var(--ink-3)]" />}
                  </span>
                ))}
                <TagInput
                  key={model.id}
                  allTags={allTags}
                  tags={model.tags}
                  onAddTag={onAddTag}
                  // The tag field's own Escape drops its draft on purpose; other unsaved edits still ask first.
                  onEscape={() => (licenseDirty || creatorDirty || editingSource || showPrintLogForm ? requestClose() : onClose())}
                  inputClassName="font-medium tabular-nums text-small px-2.5 py-1 rounded-full bg-transparent border border-dashed border-[var(--line)] text-[var(--ink-3)] w-32"
                />
              </div>
              <AutoTagBlockStatus notice={autoTagBlock.notice} error={autoTagBlock.error} onUndo={() => void autoTagBlock.undo()} />
            </div>
          </div>

          <div className="flex flex-wrap gap-2 items-center">
            <button
              onClick={onTogglePrintStatus}
              className={`hover:bg-[var(--panel-2)] hover:text-[var(--ink)] inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-small font-semibold ${
                model.printStatus === 'printed'
                  ? 'bg-[var(--good-soft,var(--accent-soft))] text-[var(--good,var(--accent))]'
                  : 'bg-[var(--panel-2)] text-[var(--ink-2)] border border-[var(--line)]'
              }`}
             {...(!canEdit ? { disabled: true, title: t('webReadOnly') } : {})}>
              {model.printStatus === 'printed' ? t('printedBadge') : t('notPrintedLabel')}
            </button>
            <button
              onClick={onToggleFavorite}
              aria-label={model.favorite ? t('favoriteRemove') : t('favoriteAdd')}
              title={model.favorite ? t('favoriteRemove') : t('favoriteAdd')}
              className={`hover:bg-[var(--panel-2)] hover:text-[var(--ink)] w-9 h-9 rounded-md border grid place-items-center ${
                model.favorite ? 'border-[var(--accent)] text-[var(--accent)] bg-[var(--accent-soft)]' : 'border-[var(--line)] text-[var(--ink-2)]'
              }`}
             {...(!canEdit ? { disabled: true, title: t('webReadOnly') } : {})}>
              <Icon name="heart" size={14} fill={model.favorite ? 'currentColor' : 'none'} />
            </button>
            <>{canEdit && <button onClick={onToggleQueue} className="text-body font-semibold text-[var(--ink-2)] hover:text-[var(--ink)]">
              {model.queuePosition === null && <Icon name="plus" size={14} />}{t(model.queuePosition !== null ? 'removeFromQueue' : 'addToQueue')}
            </button>}</>
          </div>
        </div>
      </div>
      </BundleSelectionProvider>

      {!sliced && <BuildPlateFit model={model} printers={printers} variant="page" />}

      {/* The web build lists and downloads companions only; the desktop section also edits them. */}
      <div className="rounded-[10px] border border-[var(--line)] bg-[var(--panel)] px-5 py-4">
        {import.meta.env.VITE_TARGET === 'web'
          ? <CompanionWebSection key={model.id} fileId={model.id} variant="page" />
          : <CompanionSection key={model.id} fileId={model.id} variant="page" />}
      </div>

      {/* A current row explains itself in the print data card; the old hint stays for a file not read yet. */}
      {showsFilament && isFilamentUsageMissing(model) && !model.printInfo?.readerCurrent && <FilamentUsageMissing />}

      {showsPrintData(model) && (
        <PrintDataCard
          key={model.id}
          model={model}
          variant="page"
          footer={weightKnown && showsFilament && (
            <>
              <FilamentCheckSection
                check={filamentCheck.checks?.get(model.id) ?? null}
                error={filamentCheck.error}
              />
              {model.costEstimate && (
                <div className="flex items-center justify-between gap-2 mt-3 pt-3 border-t border-[var(--line)] text-body">
                  <span className="text-[var(--ink-3)]">
                    {t('metaCostEstimate')}
                    {model.costEstimate.hasUnpricedFilaments && (
                      <span title={t('costEstimateUnpricedHint')} className="ml-1 text-[var(--ink-3)]">
                        *
                      </span>
                    )}
                  </span>
                  <span className="font-medium tabular-nums tabular-nums">
                    {model.costEstimate.totalCost === null
                      ? t('noValue')
                      : formatPrice(model.costEstimate.totalCost, language)}
                  </span>
                </div>
              )}
            </>
          )}
        />
      )}

      <div className="rounded-[10px] border border-[var(--line)] bg-[var(--panel)] px-5 py-4">
        <div className="flex items-center justify-between mb-3">
          <p className="ui-label text-[var(--ink-3)]">
            {t('printLogHeading')}
          </p>
          {!showPrintLogForm && (
            <>{canEdit && <button
              onClick={() => setShowPrintLogForm(true)}
              className="text-small font-semibold text-[var(--accent)] hover:underline"
             aria-label={t('printLogAddButton')}>
              <Icon name="plus" size={14} /> {t('printLogAddButton').replace(/^\+\s*/, '')}
            </button>}</>
          )}
        </div>

        {showPrintLogForm && (
          <div className="flex flex-col gap-2 mb-4 p-3 rounded-[6px] border border-dashed border-[var(--line-strong)]">
            <input
              type="date"
              value={printLogDate}
              onChange={(e) => setPrintLogDate(e.target.value)}
              className="bg-[var(--panel-2)] border border-[var(--line)] rounded px-2 py-1 text-body"
            />
            <textarea
              value={printLogNote}
              onChange={(e) => setPrintLogNote(e.target.value)}
              placeholder={t('printLogNotePlaceholder')}
              rows={2}
              className="bg-[var(--panel-2)] border border-[var(--line)] rounded px-2 py-1 text-body resize-none"
            />
            <div className="flex items-center gap-2">
              {isReadOnly() && canEdit && <label>{t('printLogPhotoButton')}
                <input type="file" accept="image/*" onChange={async event => {
                  const file = event.currentTarget.files?.[0];
                  event.currentTarget.value = '';
                  if (!file) return;
                  try { setPrintLogPhoto(await readPrintLogPhoto(file)); }
                  catch (error) { reportMetadataError(t(error instanceof Error && error.message === 'webPhotoTooLarge' ? 'webPhotoTooLarge' : 'webPhotoFormat')); }
                }} />
              </label>}
              <>{!isReadOnly() && <button
                onClick={pickPrintLogPhoto}
                className="h-7 px-3 rounded-[3px] border border-[var(--line)] bg-transparent text-[var(--ink-2)] text-small hover:border-[var(--accent)]"
              >
                {t('printLogPhotoButton')}
              </button>}</>
              {printLogPhoto && (
                <img
                  src={`data:image/png;base64,${printLogPhoto}`}
                  alt=""
                  className="w-8 h-8 rounded object-cover border border-[var(--line)]"
                />
              )}
            </div>
            <div className="flex gap-2 justify-end">
              <>{canEdit && <button
                onClick={() => {
                  setShowPrintLogForm(false);
                  setPrintLogNote('');
                  setPrintLogPhoto(null);
                }}
                className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] h-7 px-3 rounded-[3px] border border-[var(--line)] bg-transparent text-[var(--ink-2)] text-small"
              >
                {t('printLogCancelButton')}
              </button>}</>
              <>{canEdit && <button
                onClick={submitPrintLogEntry}
                className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] h-7 px-3 rounded-[3px] bg-[var(--accent)] text-[var(--accent-ink)] text-small font-semibold"
              >
                {t('printLogSaveButton')}
              </button>}</>
            </div>
          </div>
        )}

        {printLogEntries.length === 0 ? (
          <p className="text-body text-[var(--ink-3)]">{t('printLogEmpty')}</p>
        ) : (
          <div className="flex flex-col gap-2.5">
            {printLogEntries.map((entry) => (
              <div key={entry.id} className="flex items-start gap-2.5 text-body">
                {entry.photoImage && (
                  <img
                    src={entry.photoImage}
                    alt=""
                    className="w-10 h-10 rounded object-cover border border-[var(--line)] flex-none"
                  />
                )}
                <div className="flex-1 min-w-0">
                  <div className="font-medium tabular-nums text-[var(--ink-3)]">
                    {new Date(entry.printedAt).toLocaleDateString(language, { timeZone: 'UTC' })}
                  </div>
                  {entry.note && <div className="text-[var(--ink-2)]">{entry.note}</div>}
                </div>
                <>{canEdit && <button
                  onClick={() =>
                    deletePrintLogEntry(entry.id).catch((e) =>
                      (console.error('[print-log] deleting failed:', e), reportMetadataError(e)),
                    )
                  }
                  className="text-[var(--ink-3)] hover:text-red-400 flex-none"
                >
                  <Icon name="close" size={14} />
                </button>}</>
              </div>
            ))}
          </div>
        )}
        {printLogError && <p className="text-small text-red-400"><ErrorText error={printLogError} /></p>}
      </div>

      <footer className="flex items-center justify-between gap-4 flex-wrap rounded-[10px] border border-[var(--line)] bg-[var(--panel)] px-4 py-3.5 mt-auto">
        <span className="font-code text-small text-[var(--ink-3)] break-all">{displayName(model.path)}</span>
        <div className="flex gap-2.5 items-center flex-wrap min-w-0">
          {!isReadOnly() && (confirmDelete ? (
            <div
              role="group"
              aria-labelledby="detail-delete-question"
              className="flex gap-2.5 items-center flex-wrap"
            >
              <span id="detail-delete-question" className="text-body font-medium text-[var(--ink)]">{t('deleteConfirmQuestion')}</span>
              <button
                ref={cancelDeleteRef}
                onClick={() => { setConfirmDelete(false); deleteTriggerFocusPending.current = true; }}
                className="px-4 py-2 rounded-md border border-[var(--line-strong)] text-body font-semibold text-[var(--ink)] hover:border-[var(--accent)] hover:text-[var(--accent)]"
              >
                {t('cancel')}
              </button>
              <button {...lockProps} onClick={() => { setConfirmDelete(false); onDelete(); }} className="px-4 py-2 rounded-md border border-red-400 text-body font-semibold text-red-400 hover:bg-[var(--panel-2)]">
                {t('modelMenuTrash')}
              </button>
            </div>
          ) : (
            <button ref={deleteTriggerRef} {...lockProps} onClick={() => setConfirmDelete(true)} className="px-4 py-2 rounded-md border border-[var(--line)] text-body font-semibold text-red-400 hover:border-red-400">
              {t('modelMenuTrash')}
            </button>
          ))}
          <button
            onClick={onRescanMetadata}
            className="px-4 py-2 rounded-md border border-[var(--line)] text-body font-semibold text-[var(--ink-2)] hover:border-[var(--line-strong)] disabled:opacity-40 disabled:cursor-default"
            {...(!canEdit ? { disabled: true, title: t('webReadOnly') } : {})}
          >
            {t('rescanMetadataButton')}
          </button>
          <div className="relative">
            <>{canEdit && <button
              onClick={() => setAddToCollectionMenuOpen((prev) => !prev)}
              className="px-4 py-2 rounded-md border border-[var(--line)] text-body font-semibold text-[var(--ink-2)] hover:border-[var(--line-strong)]"
            >
              {t('addToCollectionLabel')}
            </button>}</>
            {canEdit && addToCollectionMenuOpen && (
              <div data-navigation-menu className="absolute bottom-11 right-0 min-w-[220px] max-w-[360px] py-1.5 bg-[var(--panel)] border border-[var(--line)] rounded shadow-[var(--shadow)] z-40">
                {collections.map((c) => (
                  <button
                    key={c.id}
                    title={c.name}
                    onClick={() => {
                      onAddToCollection(c.id);
                      setAddToCollectionMenuOpen(false);
                    }}
                    className="w-full text-left px-3 py-1.5 text-body text-[var(--ink)] hover:bg-[var(--panel-2)] cursor-pointer whitespace-nowrap overflow-hidden text-ellipsis"
                  >
                    {c.name}
                  </button>
                ))}
                {collections.length === 0 && (
                  <div className="px-3 py-1.5 font-medium tabular-nums text-caption text-[var(--ink-3)]">
                    {t('noCollectionsEmptyState')}
                  </div>
                )}
              </div>
            )}
          </div>
          <DownloadFileButton fileId={model.id} />
          <RevealFileButton fileId={model.id} />
          <SplitModelButton model={model}
            className="px-3 py-2 rounded-md border border-[var(--line)] text-small font-semibold text-[var(--ink-2)] hover:text-[var(--accent)] disabled:opacity-50" />
          <SplitAiButton model={model}
            className="px-3 py-2 rounded-md border border-[var(--line)] text-small font-semibold text-[var(--ink-2)] hover:text-[var(--accent)] disabled:opacity-50" />
          <SaveAsStlButton model={model}
            className="px-3 py-2 rounded-md border border-[var(--line)] text-small font-semibold text-[var(--ink-2)] hover:text-[var(--accent)] disabled:opacity-50" />
          <WebSlicerMenu key={`slicer-${model.id}`} fileId={model.id} fileName={model.name} fileType={model.fileType} className="px-4 py-2 rounded-md bg-[var(--accent)] text-[var(--accent-ink)] text-body font-semibold disabled:opacity-50" />
          <WebFileActions key={`fileops-${model.id}`} fileIds={[model.id]} name={model.name} />
              <WebRemoveFromCatalogButton key={`remove-${model.id}`} name={model.name} onRemove={onRemoveFromCatalog} />
          {container && <CatalogWebButton key={model.id} fileId={model.id} fileName={model.name} />}
          {!container && !sliced && (<>{!isReadOnly() && <button
            onClick={() => onOpenInSlicer()}
            disabled={slicers.length === 0}
            className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] px-4 py-2 rounded-md bg-[var(--accent)] text-[var(--accent-ink)] text-body font-semibold disabled:opacity-50"
          >
            {t('openInSlicer')} <Icon name="external" size={14} />
          </button>}</>)}
        </div>
      </footer>
      {slicerError && <p className="text-small text-red-400"><ErrorText error={slicerError} /></p>}
      {rescanError && <p className="text-small text-red-400"><ErrorText error={rescanError} /></p>}
      {rescanSuccess && (
        <p className="text-small text-[var(--good,var(--accent))]">{t('rescanMetadataSuccess')}</p>
      )}
    </div>
  );
}
