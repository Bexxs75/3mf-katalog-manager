import { isSlicedOutput } from './lib/fileKind';
import { contextSelection, selectionState, runModelSelection } from './lib/modelMenuActions';
import { WhatsNewDialog } from './components/WhatsNewDialog';
import { useWhatsNew } from './hooks/useWhatsNew';
import { subscribeFileOpsApplied, subscribeFileOpsMoved, subscribeFileOpsRefresh, subscribeFileOpsTrashed } from './lib/fileOps';
import { MIN_BUNDLE_MEMBERS } from './lib/bundles';
import { splitPartIds } from './lib/bundleMembers';
import { selectAllIds } from './lib/catalogFilters';
import { canEditMetadata, canManageFiles, useCanEditMetadata, useCanManageFiles } from './lib/webSession';
import { reportMetadataError } from './lib/metadataErrors';
import { WebImport } from './components/WebImport';
import { isReadOnly } from './lib/readOnly';
import { DownloadSlicerView } from './components/DownloadSlicerView';
import { useRuntimeEnvironment } from './hooks/useRuntimeEnvironment';
import { NetworkFilesystemWarning } from './components/NetworkFilesystemWarning';
import { KeyboardTipsDialog } from './components/KeyboardTipsDialog';
import { useSingleKeyShortcuts } from './hooks/useSingleKeyShortcuts';
import { ModelLayoutContext } from './hooks/ModelLayoutContext';
import { requestMissingModelImages, useModelImages } from './hooks/useModelImages';
import { ImportLockContext } from './hooks/ImportLockContext';
import { PlateOverviewContext } from './hooks/PlateOverviewContext';
import { useDuplicateRemoval } from './hooks/useDuplicateRemoval';
import { PlateOverviewDialog } from './components/PlateOverviewDialog';
import { SplitterView } from './components/SplitterView';
import type { LeaveGuard } from './lib/splitterGuard';
import { SplitterNavigationContext, type OpenSplitterOptions } from './hooks/SplitterNavigationContext';
import { AiAccessProvider } from './hooks/AiAccessContext';
import { canSplitWithAi } from './components/SplitModelButton';
import { offerAiModel } from './lib/api/splitter';
import { StlExportDialog } from './components/StlExportDialog';
import { modelFileType } from './lib/stlExport';
import { PrintDataRereadProvider } from './hooks/usePrintDataReread';
import { PrinterManagerView } from './components/PrinterManagerView';
import { ThingiverseView } from './components/ThingiverseView';
import { getThingiverseSettings } from './lib/api/thingiverse';
import type { MainView, PrinterNavigation, FolderTrashResult } from './types';
import { useDragOutTransition } from './hooks/useDragOutTransition';
import { DragOutToast } from './components/DragOutToast';
import { DragGhost } from './components/DragGhost';
import { DragDropTip } from './components/DragDropTip';
import { resolveDisplayImage } from './lib/resolveDisplayImage';
import { useFolderExpansion } from './hooks/useFolderExpansion';
import { detailNeighbor, type DetailDirection } from './hooks/useDetailNavigation';
import { useSidebarWidth } from './hooks/useSidebarWidth';
import { invoke } from './lib/transport';
import { useCallback, useContext, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { Header } from './components/Header';
import { isWebGLUnavailable } from './lib/webglAvailability';
import { fileKindOf } from './lib/fileKind';
import { nextRendererGeneration, snapshotQueue } from './lib/snapshotQueue';
import { Rail } from './components/Rail';
import { SettingsPanel } from './components/SettingsPanel';
import { parseSettingsHash, settingsHash, type SettingsRequest, type SettingsSectionId, type SettingsTarget } from './lib/settingsNav';
import { ContextMenu } from './components/ContextMenu';
import { FilamentView } from './components/FilamentView';
import { ImportProgressRow } from './components/ImportProgressRow';
import { ErrorText } from './diagnostics/ErrorText';
import { ImportSummaryBanner } from './components/ImportSummaryBanner';
import { BulkDeleteFailureBanner } from './components/BulkDeleteFailureBanner';
import { DateRenameBanner } from './components/DateRenameBanner';
import { ArchiveImportDialog } from './components/ArchiveImportDialog';
import { CatalogCleanupDialog } from './components/CatalogCleanupDialog';
import { WebBackgroundSnapshots } from './components/WebBackgroundSnapshots';
import { BackgroundSnapshotRenderer } from './components/BackgroundSnapshotRenderer';
import { MoveToast } from './components/MoveToast';
import { MoveTargetDialog } from './components/MoveTargetDialog';
import { RenameToast } from './components/RenameToast';
import { FolderTrashToast } from './components/FolderTrashToast';
import { CatalogSetupDialog } from './components/CatalogSetupDialog';
import { PrintTechnologyPrompt } from './components/PrintTechnologyPrompt';
import { SlicerReportNotice } from './components/SlicerReportNotice';
import { SlicerReportInbox } from './components/SlicerReportInbox';
import { useSlicerReports } from './hooks/SlicerReportsContext';
import { TrashView } from './components/TrashView';
import { CatalogWorkspace } from './components/CatalogWorkspace';
import { UpgradeNoticeDialog } from './components/UpgradeNoticeDialog';
import { NoticeStack } from './components/NoticeStack';
import { RemovalBackupNotice } from './components/RemovalBackupNotice';
import { UnreachableRemovalDialog } from './components/UnreachableRemovalDialog';
import { noteRemovalBackup } from './lib/removalBackup';
import { StorageSlowNotice } from './components/StorageSlowNotice';
import { StartSyncBanner } from './components/StartSyncBanner';
import { TestBuildBanner } from './components/TestBuildBanner';
import { useStartSync } from './hooks/useStartSync';
import { requestDiskSync } from './lib/api/diskSync';
import { UpdateToast } from './components/UpdateToast';
import { LinuxMenuPrompt } from './components/LinuxMenuPrompt';
import { TrayLabelSync } from './components/TrayLabelSync';
import { useTheme } from './hooks/useTheme';
import { useDetailPanel } from './hooks/useDetailPanel';
import { useUiDensity } from './hooks/UiDensityContext';
import { useSlicers } from './hooks/useSlicers';
import { useDisplayPreference } from './hooks/useDisplayPreference';
import { useCatalogBaseDir, useRegisterCatalogBaseDirOnStartup } from './hooks/useCatalogBaseDir';
import { licenseUsage } from './lib/licenses';
import { matchesCreator } from './lib/creators';
import { modelMayFitBed } from './lib/buildPlateFit';
import { useCatalogStore } from './hooks/useCatalogStore';
import { useCatalogFilters } from './hooks/useCatalogFilters';
import { useBundles } from './hooks/useBundles';
import { useBundleActions } from './hooks/useBundleActions';
import { BundleDialog } from './components/BundleDialog';
import { useBundleSuggestions } from './hooks/useBundleSuggestions';
import { BundleSuggestionsDialog } from './components/BundleSuggestionsDialog';
import { BundleSuggestionHint } from './components/BundleSuggestionHint';
import { BundleDeleteChoiceDialog } from './components/BundleDeleteChoiceDialog';
import { SlicerEachConfirmDialog } from './components/SlicerEachConfirmDialog';
import { SlicerManyErrorNotice } from './components/SlicerManyErrorNotice';
import { BundleContextMenu } from './components/BundleContextMenu';
import { BundleToast } from './components/BundleToast';
import type { BulkBundleActions } from './components/BulkActionToolbar';
import type { BundleViewActions } from './components/BundlePanel';
import { selectionBundleState } from './lib/bundleEdit';
import { loadBundleCollapse, saveBundleCollapse } from './lib/bundleCollapsePreference';
import { EMPTY_FILTER, splitByPrintData } from './lib/printDataFilter';
import { useCollections } from './hooks/useCollections';
import { useFolderDragAndDrop } from './hooks/useFolderDragAndDrop';
import { NO_FOLDER_COLLAPSE_KEY, useCollapsedFolders } from './hooks/useCollapsedFolders';
import { useFileImport } from './hooks/useFileImport';
import { useOpenRequests } from './hooks/useOpenRequests';
import { releaseExternalSource, type OpenRequest } from './lib/api/openRequests';
import { OpenFilesDialog, type ExternalRequest } from './components/OpenFilesDialog';
import { ExternalDragContext, useExternalDropTarget } from './hooks/useExternalDropTarget';
import { DropRejectedNotice } from './components/DropRejectedNotice';
import { useSourceFolderCheck } from './hooks/useSourceFolderCheck';
import { SourceFolderNotice } from './components/SourceFolderNotice';
import { SourceFilesDialog } from './components/SourceFilesDialog';
import { rejectSourceFiles } from './lib/api/sourceFolders';
import { useCatalogBackup } from './hooks/useCatalogBackup';
import { useCatalogCleanup } from './hooks/useCatalogCleanup';
import { useBulkSelection } from './hooks/useBulkSelection';
import { useSlicerLauncher } from './hooks/useSlicerLauncher';
import { useUpdater } from './hooks/useUpdater';
import { useHasStepPreview } from './hooks/useHasStepPreview';
import { useKeyboardShortcuts, scrollTileIntoView } from './hooks/useKeyboardShortcuts';
import { usePrinterLink } from './hooks/usePrinterLink';
import { usePrinters } from './hooks/usePrinters';
import { useLanguage, useT } from './i18n/LanguageContext';
import { SettingsWindowHost } from './components/SettingsWindowHost';
import { registerMacSettings } from './lib/uiSettings';
import { openSettingsWindow, closeSettingsWindow, settingsWindowSupported } from './lib/settingsWindow';
import { useUiSettingsRefresh } from './hooks/useSettingsSync';

export default function App() {
  const layouts = useContext(ModelLayoutContext);
  const { setting, setTheme } = useTheme();
  const { density, setDensity } = useUiDensity();
  const { detailPanel, setDetailPanel, defaultDetailPanel, setDefaultDetailPanel } = useDetailPanel();
  const { slicers, primaryId, addSlicer, addSlicerError, removeSlicer, setPrimary } = useSlicers();
  const { preference: displayPreference, setPreference: setDisplayPreference } = useDisplayPreference();
  const { catalogBaseDir, setCatalogBaseDir, setupSeen, markSetupSeen, resetCatalogSetup } = useCatalogBaseDir();
  const printerLink = usePrinterLink();
  const printers = usePrinters();

  const [detailModelId, setDetailModelId] = useState<string | null>(null);
  // Start sync, companions, date rename, move history and the Linux menu have no web server command.
  const web = import.meta.env.VITE_TARGET === 'web';
  const collections = useCollections();
  const store = useCatalogStore({
    detailModelId, preselectFirst: detailPanel === 'pinned',
    // Web mutations and batch restore/undo already use fileOpsRefresh below.
    onTrashChange: web ? undefined : collections.refreshMembership,
  });
  useRegisterCatalogBaseDirOnStartup(catalogBaseDir, store.refreshFolders);
  const { language } = useLanguage();
  const t = useT();
  const bundleStore = useBundles();
  const { bundles, refreshBundles } = bundleStore;
  const suggestions = useBundleSuggestions({ models: store.models, bundles, enabled: useCanEditMetadata() });
  const [collapseBundles, setCollapseBundlesState] = useState(loadBundleCollapse);
  const setCollapseBundles = useCallback((collapse: boolean) => { setCollapseBundlesState(collapse); saveBundleCollapse(collapse); }, []);
  // The settings window changes this one too.
  useUiSettingsRefresh(loadBundleCollapse, setCollapseBundlesState);
  // The search also finds a bundle by its name, but only while the bundle is shown as a card.
  const filters = useCatalogFilters(store.models, store.folders, language, printers.printers, collapseBundles ? bundles : undefined);
  // Files that move into or out of the trash change which bundle members count; read the bundles again then.
  const trashedCount = store.trashModels.length;
  useEffect(() => {
    refreshBundles().catch(error => console.error('[bundles] refresh failed:', error));
  }, [refreshBundles, trashedCount, store.models.length]);
  const collapsedFolders = useCollapsedFolders();
  const expansion = useFolderExpansion();
  const sidebarWidth = useSidebarWidth();
  // Models without a folder form their own group in the folder views, so
  // "everything collapsed" has to include that group when it exists.
  const folderIds = new Set(store.folders.map((folder) => folder.id));
  const hasNoFolderGroup = store.models.some((model) => !folderIds.has(model.folderId));
  const allFoldersCollapsed = expansion.expanded.size === 0
    && store.folders.every((folder) => collapsedFolders.isCollapsed(folder.id))
    && (!hasNoFolderGroup || collapsedFolders.isCollapsed(NO_FOLDER_COLLAPSE_KEY));
  const toggleAllFolders = () => {
    if (allFoldersCollapsed) {
      const parents = new Set(store.folders.map((folder) => folder.parentId));
      expansion.setAll(store.folders.filter((folder) => parents.has(folder.id)).map((folder) => folder.id), true);
      collapsedFolders.expandAll();
    } else {
      expansion.setAll([], false);
      collapsedFolders.collapseAll(store.folders.map((folder) => folder.id));
    }
  };

  const { container } = useRuntimeEnvironment();
  const [requestedMainView, setMainView] = useState<MainView>('catalog');
  // The Thingiverse area exists only on the desktop and only while its switch is on.
  const [thingiverseEnabled, setThingiverseEnabled] = useState(false);
  const thingiverseAllowed = thingiverseEnabled && import.meta.env.VITE_TARGET !== 'web';
  const mainView = requestedMainView === 'downloads' && !container ? 'catalog'
    : requestedMainView === 'thingiverse' && !thingiverseAllowed ? 'catalog'
    : requestedMainView === 'splitter' && import.meta.env.VITE_TARGET === 'web' ? 'catalog' : requestedMainView;
  useEffect(() => {
    if (import.meta.env.VITE_TARGET === 'web') return;
    getThingiverseSettings().then(s => setThingiverseEnabled(s.enabled)).catch(e => console.error('Reading the Thingiverse setting failed', e));
  }, []);
  useEffect(() => {
    // Switched off while open: leave the area for good, or switching on again would drop the user back into it.
    if (!thingiverseAllowed && requestedMainView === 'thingiverse') setMainView('catalog');
  }, [thingiverseAllowed, requestedMainView]);
  // Files the system handed over ("Open with"); the effect further down shows them once the start-up dialogs are done.
  const openRequests = useOpenRequests();
  const slicerReports = useSlicerReports();
  const externalDrop = useExternalDropTarget({ enabled: mainView === 'catalog', folders: store.folders, catalogBaseDir });
  const fileImport = useFileImport({
    enabled: mainView === 'catalog',
    resolveDropTarget: externalDrop.resolve,
    onDropRejected: externalDrop.reject,
    catalogBaseDir,
    activeFolderId: filters.activeFolderId,
    rootFolderId: store.folders.find(f => f.path === catalogBaseDir)?.id,
    targetName: store.folders.find(f => f.id === filters.activeFolderId)?.name ?? catalogBaseDir ?? undefined,
    onImported: store.mergeImported,
    onAdded: suggestions.notifyAdded,
    refreshTags: store.refreshTags,
    refreshFolders: store.refreshFolders,
    refreshFiles: store.refreshFiles,
  });
  const archiveTargetDefault = fileImport.archiveDropTarget ??
    store.folders.find((f) => f.id === filters.activeFolderId)?.path ?? catalogBaseDir;
  const backup = useCatalogBackup();
  const cleanup = useCatalogCleanup();
  const removeDuplicates = useDuplicateRemoval(store.refetchAfterPartialDelete);
  // Set once the undo steps exist (below): every way into the trash reports its models here, so the notice can offer "Undo".
  const recordTrashed = useRef<(ids: string[]) => void>(() => {});
  const onBulkTrashed = useCallback((ids: string[]) => recordTrashed.current(ids), []);
  const bulk = useBulkSelection({
    onTrashed: onBulkTrashed,
    models: store.models,
    setModels: store.setModels,
    refreshFolders: store.refreshFolders,
    refreshTags: store.refreshTags,
    refreshTrash: store.refreshTrash,
    refetchAfterPartialDelete: store.refetchAfterPartialDelete,
    bulkAddToCollection: collections.bulkAddToCollection,
    bulkRemoveFromCollection: collections.bulkRemoveFromCollection,
  });
  const dragDrop = useFolderDragAndDrop(store.models, store.folders, {
    refreshFolders: store.refreshFolders,
    refreshFiles: store.refreshFiles,
    onMoved: bulk.deselectBulk,
  }, collections, catalogBaseDir, bulk.selectedForBulk);
  recordTrashed.current = dragDrop.recordTrashed;
  useEffect(() => subscribeFileOpsTrashed(ids => recordTrashed.current(ids)), []);

  const dragOut = useDragOutTransition({ active: dragDrop.draggedFileId !== null, ids: dragDrop.draggedFileIds, models: store.models, onHandOver: dragDrop.cancelFileDrag });

  const [uploadRefreshKey, setUploadRefreshKey] = useState(0);
  const [webImportOpen, setWebImportOpen] = useState(false);
  const [tipsOpen, setTipsOpen] = useState(false);
  const [singleKeyShortcuts, setSingleKeyShortcuts] = useSingleKeyShortcuts();
  // In the browser the address (#einstellungen/<section>) decides whether the settings are open.
  const [settingsOpen, setSettingsOpen] = useState(() => web && parseSettingsHash(window.location.hash).open);
  const closeSettings = useCallback(() => setSettingsOpen(false), []);
  // Keep scan failures visible in settings until a results dialog actually opens.
  useEffect(() => { if (web && cleanup.cleanupDialogOpen) closeSettings(); }, [cleanup.cleanupDialogOpen, closeSettings]);
  // The last section used stays for the session; a request names the section the settings should show.
  const [settingsSection, setSettingsSection] = useState<SettingsSectionId | null>(() => (web ? parseSettingsHash(window.location.hash).section : null));
  // The section the address itself named when the settings opened (a bookmark, a typed address): on a narrow screen that
  // opens its content at once. Opening by the gear, with only the remembered section, does not count.
  const [settingsEntry, setSettingsEntry] = useState<SettingsSectionId | null>(() => (web ? parseSettingsHash(window.location.hash).section : null));
  useEffect(() => { if (!settingsOpen) setSettingsEntry(null); }, [settingsOpen]);
  useEffect(() => {
    if (!web) return;
    const follow = () => {
      const route = parseSettingsHash(window.location.hash);
      setSettingsOpen(route.open);
      if (route.section) setSettingsSection(route.section);
      setSettingsEntry(route.open ? route.section : null);
    };
    window.addEventListener('hashchange', follow);
    window.addEventListener('popstate', follow);
    return () => { window.removeEventListener('hashchange', follow); window.removeEventListener('popstate', follow); };
  }, [web]);
  useEffect(() => {
    if (!web) return;
    const route = parseSettingsHash(window.location.hash);
    if (settingsOpen) {
      const wanted = settingsHash(settingsSection);
      // Opening adds a history entry, so "back" returns to the catalog; changing the section only rewrites the address.
      if (!route.open) window.history.pushState({ settings: true }, '', wanted);
      else if (window.location.hash !== wanted) window.history.replaceState(window.history.state, '', wanted);
    } else if (route.open) {
      if (window.history.state?.settings) window.history.back();
      else window.history.replaceState(null, '', window.location.pathname + window.location.search);
    }
  }, [web, settingsOpen, settingsSection]);
  const [settingsRequest, setSettingsRequest] = useState<SettingsRequest | null>(null);
  const requestCount = useRef(0);
  // The panel inside this window: the browser's full page, and the fallback when the settings window cannot be opened.
  const showSettingsPanel = useCallback((target?: SettingsTarget) => {
    if (target) setSettingsRequest({ target, nonce: ++requestCount.current });
    setSettingsOpen(true);
  }, []);
  // The desktop shows the settings in a window of their own (an open one only comes forward); if that fails, the panel takes over.
  const openSettings = useCallback((target?: SettingsTarget) => {
    if (!settingsWindowSupported()) { showSettingsPanel(target); return; }
    openSettingsWindow(target, t('settingsTitle')).catch(error => {
      console.error('[settings] the settings window could not be opened; showing the panel instead:', error);
      showSettingsPanel(target);
    });
  }, [showSettingsPanel, t]);
  useEffect(() => registerMacSettings(t('settingsTitle'), openSettings), [openSettings, t]);
  // A request that was served must not move the panel again when it is opened the next time.
  useEffect(() => { if (!settingsOpen) setSettingsRequest(null); }, [settingsOpen]);
  const sourceCheck = useSourceFolderCheck({
    ready: !store.initialLoading,
    jobActive: fileImport.jobActive,
    // Without a source folder the check has nothing to do; show where to add one.
    onNoFolders: () => openSettings('sourceFolders'),
  });
  const slicerLauncher = useSlicerLauncher(slicers, primaryId, () => openSettings('slicers'));
  const update = useUpdater();

  // Whether this start is the very first one decides how "what do you print with" is asked.
  const firstRunRef = useRef(!setupSeen);
  const [setupDialogOpen, setSetupDialogOpen] = useState(import.meta.env.VITE_TARGET !== 'web' && !setupSeen);
  // The update notice goes before other start-up questions, so they wait for it.
  const [upgradeNoticeSettled, setUpgradeNoticeSettled] = useState(web);
  const [printTechnologySettled, setPrintTechnologySettled] = useState(web);
  const [linuxMenuSettled, setLinuxMenuSettled] = useState(web);
  const [openFiles, setOpenFiles] = useState<OpenRequest[] | null>(null);
  const whatsNew = useWhatsNew({
    wait: setupDialogOpen || !upgradeNoticeSettled, firstRun: firstRunRef.current, web,
    reopenBlocked: !printTechnologySettled || !linuxMenuSettled || openFiles !== null,
  });
  const [contextMenu, setContextMenu] = useState<{ modelId: string; x: number; y: number; bundleId?: string; initialView?: 'move' | 'rename' | 'confirmRemove' | 'confirmDelete' } | null>(null);
  const [confirmEmptyTrash, setConfirmEmptyTrash] = useState(false);

  const reloadAfterDiskSync = () => Promise.all([
    store.refreshFiles(), store.refreshFolders(), store.refreshTags(), store.refreshTrash(),
    collections.refreshCollections(),
    ...(collections.activeCollection ? [collections.refreshCollectionModels(collections.activeCollection)] : []),
  ]);
  // Not while the first-run dialog is open, in the trash or other views, or during an import.
  const canManageFilesNow = useCanManageFiles();
  const startSync = useStartSync(
    (!web || canManageFilesNow) && !store.initialLoading && !store.initialLoadFailed && store.folders.length > 0 && !setupDialogOpen && mainView === 'catalog' && !fileImport.jobActive,
    reloadAfterDiskSync,
  );
  // "Open with": one cataloged file opens its detail page; anything else asks first (view only / list).
  const openRequestsReady = !web && !openFiles && !store.initialLoading && !store.initialLoadFailed && store.folders.length > 0 && !setupDialogOpen && upgradeNoticeSettled && whatsNew.settled && printTechnologySettled && linuxMenuSettled && !whatsNew.versions.length;
  const pendingOpenCount = openRequests.requests.length;
  useEffect(() => {
    if (!openRequestsReady || pendingOpenCount === 0) return;
    const taken = openRequests.consume();
    const only = taken.length === 1 ? taken[0] : null;
    if (only?.kind === 'catalog') {
      setMainView('catalog');
      store.selectModel(only.fileId);
      store.ensureFullModel(only.fileId);
      setDetailModelId(only.fileId);
    } else if (taken.length > 0) setOpenFiles(taken);
  }, [openRequestsReady, pendingOpenCount]); // eslint-disable-line react-hooks/exhaustive-deps
  const closeOpenFiles = (files: ExternalRequest[], release: boolean) => {
    setOpenFiles(null);
    if (release) for (const file of files) void releaseExternalSource(file.sourceId).catch(error => console.warn('[open] releasing a source failed:', error));
  };
  const [moveDialog, setMoveDialog] = useState<{ ids: string[] } | null>(null);
  const moveReturnFocus = useRef<HTMLElement | null>(null);
  const focusCatalogMain = () => document.querySelector<HTMLElement>('[data-catalog-main]')?.focus();
  const tileOf = (id: string) => document.querySelector<HTMLElement>(`[data-model-id="${CSS.escape(id)}"]`);
  // Moving is a catalog action like any other: not while an import is running.
  const openMoveDialog = (ids: string[], returnTo: HTMLElement | null) => {
    if (fileImport.jobActive || ids.length === 0) return;
    moveReturnFocus.current = returnTo;
    setMoveDialog({ ids });
  };
  const confirmMove = async (folderId: string) => {
    if (!moveDialog) return;
    const { ids } = moveDialog;
    setMoveDialog(null);
    await dragDrop.moveFiles(ids, folderId);
    // The tile the dialog was opened from may be gone after the move; keep focus inside the catalog.
    if (!moveReturnFocus.current?.isConnected) focusCatalogMain();
  };
  useEffect(() => { dragDrop.clearUndo(); }, [catalogBaseDir, dragDrop.clearUndo]);
  const refreshAfterRemoval = (includeActiveCollection = true) => {
    store.setSelectedId(null);
    setDetailModelId(null);
    bulk.clearBulkSelection();
    void Promise.all([store.refreshFiles(), store.refreshFolders(), store.refreshTags(),
      store.refreshTrash(), collections.refreshCollections(), printerLink.refresh(),
      ...(includeActiveCollection && collections.activeCollection ? [collections.refreshCollectionModels(collections.activeCollection)] : []),
    ]).then(() => requestMissingModelImages()) // issue #103: the cards left over must get their pictures again
      .catch((e) => console.error('[catalog] refresh after removal failed:', e));
  };
  const fileOpsRefresh = useRef<() => Promise<unknown>>(async () => {});
  fileOpsRefresh.current = async () => {
    setUploadRefreshKey(key => key + 1);
    await Promise.all([
      store.refreshFiles(), store.refreshFolders(), store.refreshTags(), store.refreshTrash(),
      collections.refreshCollections(), printerLink.refresh(), printers.refresh(),
      ...(collections.activeCollection ? [collections.refreshCollectionModels(collections.activeCollection)] : []),
    ]);
  };
  useEffect(() => subscribeFileOpsRefresh(() => fileOpsRefresh.current()), []);
  // Deleted/restored/purged IDs must not linger in any selection (detail, bulk, trash).
  const dropSelection = useRef<(ids: string[]) => void>(() => {});
  dropSelection.current = (ids) => {
    store.setSelectedId(previous => previous && ids.includes(previous) ? null : previous);
    setDetailModelId(previous => previous && ids.includes(previous) ? null : previous);
    bulk.deselectBulk(ids);
  };
  useEffect(() => subscribeFileOpsApplied(ids => dropSelection.current(ids)), []);
  // Like the desktop move: what moved leaves the selection, what failed or never started stays marked.
  const deselectMoved = useRef<(ids: string[]) => void>(() => {});
  deselectMoved.current = (ids) => bulk.deselectBulk(ids);
  useEffect(() => subscribeFileOpsMoved(ids => deselectMoved.current(ids)), []);

  const [renameToast, setRenameToast] = useState<{ from: string; to: string; count: number } | null>(null);
  const dismissRenameToast = useCallback(() => setRenameToast(null), []);
  const hasMoveToast = !!dragDrop.moveToast;
  useEffect(() => { if (hasMoveToast) { setRenameToast(null); setTrashToast(null); } }, [hasMoveToast, dragDrop.moveToast]);
  // Same reload as after move_folder: folder paths changed, and so did the paths of the models below it.
  const onFolderRenamed = (info: { id: string; from: string; to: string; count: number }) => {
    if (!web) dragDrop.recordFolderRename({ folderId: info.id, oldName: info.from, newName: info.to });
    // One toast at a time, so an "Undo" button always belongs to the newest step.
    dragDrop.dismissMoveToast();
    setRenameToast(info);
    void Promise.all([store.refreshFolders(), store.refreshFiles()])
      .catch((e) => console.error('[folders] refresh after rename failed:', e));
  };
  const [trashToast, setTrashToast] = useState<FolderTrashResult | null>(null);
  const dismissTrashToast = useCallback(() => setTrashToast(null), []);
  // Models left the catalog list and entered the trash, so lists, selection and trash all reload.
  const onFolderTrashed = (result: FolderTrashResult) => {
    // One toast at a time; the folder notice carries the "Undo" for the models that went with it.
    dragDrop.dismissMoveToast();
    dragDrop.recordTrashed(result.trashedFileIds ?? [], { silent: true });
    setTrashToast(result);
    refreshAfterRemoval();
  };
  // Single models (detail view, context menu) on the desktop; the web reports through its file operations.
  const trashModels = async (ids: string[]) => {
    const done: string[] = [];
    try { await runModelSelection(ids, async (id) => { await store.deleteModel(id); done.push(id); }); }
    finally { if (!web && canManageFiles()) dragDrop.recordTrashed(done); }
  };
  // One notice at a time: the newest "Undo" is the one a shortcut reaches.
  const dismissOtherToasts = useCallback(() => { dragDrop.dismissMoveToast(); setRenameToast(null); setTrashToast(null); }, [dragDrop.dismissMoveToast]);
  const bundleActions = useBundleActions({
    bundleStore, models: store.models, selection: bulk.selectedForBulk, selectIds: bulk.selectAllVisible,
    collapse: collapseBundles, onBeforeToast: dismissOtherToasts,
  });
  const { dismissToast: dismissBundleToast } = bundleActions;
  const otherToastShown = !!dragDrop.moveToast || !!renameToast || !!trashToast;
  useEffect(() => { if (otherToastShown) dismissBundleToast(); }, [otherToastShown, dismissBundleToast]);
  // "Delete" on whole bundle cards asks what to do first; the plain confirmation follows only for the rest.
  const setConfirmBulkDelete = useCallback((value: boolean) => {
    if (value && bundleActions.interceptDelete()) return;
    bulk.setConfirmBulkDelete(value);
  }, [bundleActions.interceptDelete, bulk.setConfirmBulkDelete]);
  const toolbarBundleActions: BulkBundleActions = {
    canCreate: bulk.selectedForBulk.size >= MIN_BUNDLE_MEMBERS,
    canAddTo: bundles.length > 0,
    canRemove: bundleActions.state.bundledIds.length > 0,
    canDissolve: bundleActions.state.covered.length > 0,
    canEdit: bundleActions.state.exact !== null,
    onCreate: returnTo => bundleActions.openDialog({ mode: 'create', fileIds: [...bulk.selectedForBulk] }, returnTo),
    onAddTo: returnTo => bundleActions.openDialog({ mode: 'add', fileIds: [...bulk.selectedForBulk], targetId: null }, returnTo),
    onRemove: () => void bundleActions.remove(bundleActions.state.bundledIds),
    onDissolve: () => void bundleActions.dissolve(bundleActions.state.covered.map(bundle => bundle.id)),
    onEdit: returnTo => { const bundle = bundleActions.state.exact; if (bundle) bundleActions.openDialog({ mode: 'edit', bundleId: bundle.id }, returnTo); },
  };
  // The bundle whose "Which variant?" question is open in its panel (also opened from the card menu).
  const [queueAskBundleId, setQueueAskBundleId] = useState<string | null>(null);
  useEffect(() => { if (store.selectedId === null) setQueueAskBundleId(null); }, [store.selectedId]);
  const bundleView: BundleViewActions = {
    onEdit: (bundleId, returnTo) => bundleActions.openDialog({ mode: 'edit', bundleId }, returnTo),
    onDissolve: bundleId => void bundleActions.dissolve([bundleId]),
    onRemoveMember: fileId => void bundleActions.remove([fileId]),
    queueAskBundleId,
    setQueueAskBundleId,
    // The web version cannot open bundle parts in a slicer: no dead entry.
    onOpenInSlicer: web ? undefined : slicerLauncher.openManyInSlicer,
  };
  const [dateRenameOutcome, setDateRenameOutcome] = useState<{ renamed: number; failed: number } | null>(null);
  const dismissDateRenameNotice = useCallback(() => setDateRenameOutcome(null), []);
  // Names and paths changed on disk and in the catalog, so the list is reloaded rather than patched.
  const onDateRenamed = (outcome: { renamed: number; failed: number }) => {
    setDateRenameOutcome(outcome);
    void store.refreshFiles().catch((e) => console.error('[files] refresh after date rename failed:', e));
  };
  const removeCatalogModels = async (fileIds: string[], password?: string) => {
    if (!canEditMetadata()) return;
    try {
      noteRemovalBackup(await invoke('remove_files_from_catalog', password === undefined ? { fileIds } : { fileIds, password }));
      store.setModels((models) => models.filter((model) => !fileIds.includes(model.id)));
      // The entries wait in the trash (no file copy), so the notice can offer "Undo" like after "Move to trash".
      if (canManageFiles()) dragDrop.recordTrashed(fileIds, { removed: true });
      if (isReadOnly()) {
        store.setSelectedId(null);
        setDetailModelId(null);
        bulk.clearBulkSelection();
        setUploadRefreshKey(key => key + 1);
        await Promise.all([store.refreshFiles(), store.refreshFolders(), store.refreshTags(),
          collections.refreshCollections(),
          ...(collections.activeCollection ? [collections.refreshCollectionModels(collections.activeCollection)] : []),
        ]);
      } else refreshAfterRemoval();
    } catch (error) {
      reportMetadataError(error);
      throw error;
    }
  };
  // A folder removal (desktop) sent its models to the trash the same way: same notice, same "Undo".
  const onFolderRemoved = (fileIds?: string[]) => {
    if (fileIds?.length && canManageFiles()) dragDrop.recordTrashed(fileIds, { removed: true });
    refreshAfterRemoval();
  };
  const clearCatalogFilters = () => {
    collections.setActiveCollection(null);
    collections.setCollectionsGalleryOpen(false);
    filters.setActiveFolderId('all');
    filters.setActiveTag(null);
    filters.setUsage(null);
    filters.setCreator(null);
    filters.setPrintStatus(null);
    filters.setFileKind('all');
    filters.setFitPrinterId(null);
    filters.setPrintFilter(EMPTY_FILTER);
    filters.setQuery('');
    filters.setToolView(null);
  };
  // Same target as a click on the sidebar entry, but with filters cleared first:
  // an active folder or search would otherwise hide the models just imported.
  const showRecentlyAdded = () => {
    clearCatalogFilters();
    filters.setToolView('new');
    setMainView('catalog');
    // The import notice that held focus is closing; park focus on the main
    // view (once it is rendered) instead of letting it fall back to <body>.
    setTimeout(() => document.querySelector<HTMLElement>('[data-catalog-main]')?.focus(), 0);
  };
  const finishCatalogReset = () => {
    // Undo steps point at folders and files that no longer exist.
    dragDrop.clearUndo();
    dragDrop.dismissMoveToast();
    setMoveDialog(null);
    resetCatalogSetup();
    clearCatalogFilters();
    setContextMenu(null);
    setSettingsOpen(false);
    if (settingsWindowSupported()) closeSettingsWindow().catch(error => console.warn('[settings] closing the settings window failed:', error));
    setMainView('catalog');
    store.setModels([]);
    refreshAfterRemoval(false);
    setSetupDialogOpen(true);
  };

  const [printerContext, setPrinterContext] = useState<PrinterNavigation>({});
  const [splitterPreselect, setSplitterPreselect] = useState<{ id: string; name: string } | null>(null);
  // The splitter was opened with "Edit with AI": it hints at connecting an AI program while none is.
  const [splitterAi, setSplitterAi] = useState(false);
  /** The splitter area asks here before it is left with a running calculation or an unsaved result. */
  const splitterLeaveGuard = useRef<LeaveGuard | null>(null);
  const changeMainView = (v: MainView, context: PrinterNavigation = {}) => {
    if (mainView === 'splitter' && v !== 'splitter' && splitterLeaveGuard.current?.(() => applyMainView(v, context))) return;
    applyMainView(v, context);
  };
  const applyMainView = (v: MainView, context: PrinterNavigation) => {
    if (v === 'downloads' && !container) return;
    if (v === 'thingiverse' && !thingiverseAllowed) return;
    if (v === 'splitter' && import.meta.env.VITE_TARGET === 'web') return;
    setSplitterPreselect(null);
    setSplitterAi(false);
    setPrinterContext(context);
    setMainView(v);
    store.setSelectedId(null);
    bulk.clearBulkSelection();
    if (v === 'trash') store.refreshTrash();
  };

  const openSplitterArea = (model: { id: string; name: string }, options?: OpenSplitterOptions) => { changeMainView('splitter'); setSplitterPreselect(model); setSplitterAi(!!options?.ai); };

  const dragPointer = useRef<{ x: number; y: number } | null>(null);
  const draggedModel = store.models.find((model) => model.id === dragDrop.draggedFileId);
  const draggedImages = useModelImages(draggedModel ? [draggedModel.id] : []);
  const selected = store.models.find((m) => m.id === store.selectedId) ?? null;
  const detailModel = detailModelId ? store.models.find((m) => m.id === detailModelId) ?? null : null;
  const contextModel = contextMenu ? store.models.find((m) => m.id === contextMenu.modelId) ?? null : null;
  // A bundle card menu works on all living members; a file menu on the selection when the file belongs to it.
  const contextBundle = contextMenu?.bundleId ? bundles.find(bundle => bundle.id === contextMenu.bundleId) ?? null : null;
  const contextBundleModels = contextBundle
    ? contextBundle.members.flatMap(member => member.inTrash ? [] : store.models.find(model => model.id === member.fileId) ?? [])
    : [];
  // A bundle card that is part of the selection stands for the whole selection when it moves or gets a
  // collection or license; a card outside the selection (or a partly marked one) acts on its own members.
  const bundleCardSelected = contextBundleModels.length > 0 && contextBundleModels.every(model => bulk.selectedForBulk.has(model.id));
  const bundleMenuModels = contextModel && bundleCardSelected ? contextSelection(store.models, contextModel.id, bulk.selectedForBulk) : contextBundleModels;
  const bundleMenuIds = bundleMenuModels.map(model => model.id);
  const contextModels = contextModel ? contextSelection(store.models, contextModel.id, bulk.selectedForBulk) : [];
  const contextFileIds = contextModels.map(model => model.id);
  const contextStlModels = contextModels.filter(model => (isReadOnly() ? ['3mf', 'obj'] : ['3mf', 'obj', 'stp', 'step']).includes(modelFileType(model)));
  const contextPlateModels = contextModels.filter(model => model.path.toLowerCase().endsWith('.3mf'));
  const contextBundledIds = selectionBundleState(contextFileIds, bundles).bundledIds;

  // The plate overview needs the full record (plate names, weights); it is loaded when the dialog opens.
  const [pendingPlateIds, setPendingPlateIds] = useState<string[]>([]);
  const [pendingStlModels, setPendingStlModels] = useState<{ id: string; name: string; fileType: string }[]>([]);
  const [plateOverviewId, setPlateOverviewId] = useState<string | null>(null);
  const [stlExportModel, setStlExportModel] = useState<{ id: string; name: string; fileType: string } | null>(null);
  // A queue belongs to the catalog it was started in.
  useEffect(() => { if (mainView !== 'catalog') { setPendingPlateIds([]); setPendingStlModels([]); } }, [mainView]);
  const ensureFullModelRef = useRef(store.ensureFullModel);
  ensureFullModelRef.current = store.ensureFullModel;
  const openPlateOverview = useCallback((id: string) => { ensureFullModelRef.current(id); setPlateOverviewId(id); }, []);
  const plateOverviewModel = plateOverviewId ? store.models.find((m) => m.id === plateOverviewId) ?? null : null;

  const { displayedModels, printNotice } = useMemo(() => {
    if (!collections.activeCollection) return { displayedModels: filters.filtered, printNotice: filters.printNotice };
    const currentModels = new Map(store.models.map(model => [model.id, model]));
    // An open collection shows its members in collection order; only the usage and print status
    // filters apply there. Selection, detail navigation and the grid all use this one list.
    const members = collections.collectionModels.map(model => {
      const current = currentModels.get(model.id);
      return current ? { ...model, license: current.license, creator: current.creator, printStatus: current.printStatus } : model;
    })
      .filter(model => !filters.printStatus || (model.printStatus === 'printed') === (filters.printStatus === 'printed'))
      .filter(model => !filters.usage || licenseUsage(model.license) === filters.usage)
      .filter(model => matchesCreator(model, filters.creator))
      .filter(model => filters.fileKind === 'all' || fileKindOf(model) === filters.fileKind)
      .filter(model => !filters.fitBed || modelMayFitBed(model.dimensionsMm, filters.fitBed, model.plateDimensions, model.plateCount));
    // The print data filter applies in a collection as well; the notice counts what it holds back there.
    const split = splitByPrintData(members, filters.printFilter);
    return { displayedModels: split.visible, printNotice: { hidden: split.hidden, shownUnknown: split.shownUnknown, unread: split.unread } };
  }, [collections.activeCollection, collections.collectionModels, filters.filtered, filters.printNotice, filters.printFilter, filters.printStatus, filters.usage, filters.creator, filters.fileKind, filters.fitBed, store.models]);
  const filteredIds = displayedModels.map(model => model.id);
  // The subfolder switch belongs to a plain folder view in the grid only; a collection, a tool view and the
  // grouped views (Folder, List) have no folder scope and always show the whole subtree.
  const folderScope = filters.activeFolderId !== 'all' && collections.activeCollection === null && filters.toolView === null && filters.view === 'grid'
    ? {
      includeSubfolders: filters.includeSubfolders, onChange: filters.setIncludeSubfolders,
      direct: filters.filtered.filter(model => model.folderId === filters.activeFolderId).length,
      nested: filters.filtered.filter(model => model.folderId !== filters.activeFolderId).length,
    }
    : null;
  const selectAllTargetIds = () => selectAllIds(displayedModels, {
    activeFolderId: filters.activeFolderId, activeTag: filters.activeTag, query: filters.query,
    collectionActive: collections.activeCollection !== null, toolViewActive: filters.toolView !== null,
  });
  const navigateDetail = (direction: DetailDirection) => {
    const id = detailNeighbor(filteredIds, detailModelId, direction);
    if (!id) return;
    store.selectModel(id);
    store.ensureFullModel(id);
    setDetailModelId(id);
  };

  // With no batch selection, the open card of a bundle stands for the whole bundle (as in its context menu).
  const openBundleOfSelection = () => {
    if (!collapseBundles || bulk.selectedForBulk.size > 0 || !store.selectedId) return null;
    const bundle = bundles.find(candidate => candidate.members.some(member => member.fileId === store.selectedId && !member.inTrash));
    const ids = bundle?.members.flatMap(member => member.inTrash || !store.models.some(model => model.id === member.fileId) ? [] : member.fileId) ?? [];
    return bundle && ids.length > 1 ? { bundle, ids } : null;
  };

  const openSelectionMenu = (initialView: 'move' | 'rename' | 'confirmRemove' | 'confirmDelete') => {
    if (fileImport.jobActive) return;
    const ids = bulk.selectedForBulk.size ? [...bulk.selectedForBulk] : store.selectedId ? [store.selectedId] : [];
    if (!ids.length || (initialView === 'rename' && ids.length !== 1)) return;
    const openBundle = initialView === 'move' ? openBundleOfSelection() : null;
    if (openBundle) {
      const bundleBounds = tileOf(ids[0])?.getBoundingClientRect();
      setContextMenu({ modelId: ids[0], x: bundleBounds?.left ?? 0, y: bundleBounds?.top ?? 0, bundleId: openBundle.bundle.id, initialView });
      return;
    }
    const bounds = tileOf(ids[0])?.getBoundingClientRect();
    setContextMenu({ modelId: ids[0], x: bounds?.left ?? 0, y: bounds?.top ?? 0, initialView });
  };

  useKeyboardShortcuts({
    onRemoveSelection: () => openSelectionMenu('confirmRemove'),
    onRenameSelection: () => openSelectionMenu('rename'),
    onTrashSelection: () => { if (!fileImport.jobActive) { if (bulk.selectedForBulk.size) setConfirmBulkDelete(true); else openSelectionMenu('confirmDelete'); } },
    singleKeyShortcuts,
    onOpenTips: () => setTipsOpen(true),
    onOpenDetail: setDetailModelId,
    selectAllVisible: () => bulk.selectAllVisible(selectAllTargetIds()),
    filteredIds,
    selectedId: store.selectedId,
    selectModel: store.selectModel,
    hasBulkSelection: bulk.selectedForBulk.size > 0,
    openBulkDeleteConfirm: () => { if (!fileImport.jobActive) setConfirmBulkDelete(true); },
    navigationEnabled: mainView === 'catalog' && !detailModelId && !collections.collectionsGalleryOpen,
    toggleBulkSelect: bulk.toggleBulkSelect,
    onMoveSelection: web ? () => openSelectionMenu('move') : () => {
      const openBundle = openBundleOfSelection();
      const ids = openBundle ? openBundle.ids : bulk.selectedForBulk.size > 0 ? [...bulk.selectedForBulk] : store.selectedId ? [store.selectedId] : [];
      openMoveDialog(ids, ids.length === 1 ? tileOf(ids[0]) : (document.activeElement as HTMLElement | null));
    },
    onUndo: bundleActions.undoable ? bundleActions.runUndo : fileImport.jobActive ? undefined : () => void dragDrop.undo(),
  });

  useEffect(() => {
    // Runs safely after the rename commit, so the tile is already
    // at its new position (see renameFile).
    if (!store.pendingScrollToId) return;
    const id = store.pendingScrollToId;
    scrollTileIntoView(id, [...(layouts?.layouts.values() ?? [])].find(layout => layout.order.includes(id)));
    store.setPendingScrollToId(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [layouts, store.pendingScrollToId]);

  useEffect(() => {
    if (!detailModelId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (document.querySelector('[role="dialog"][aria-modal="true"]')) return;
      if (e.key !== 'Escape') return;
      // The settings panel on top (or anything else that already took this Escape) closes
      // first. The panel's own handler runs after this one, so its preventDefault alone
      // would come too late.
      if (e.defaultPrevented || settingsOpen) return;
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) return;
      setDetailModelId(null);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [detailModelId, settingsOpen]);

  useEffect(() => {
    bulk.clearBulkSelection();
    // Deliberately depends only on filter/collection changes - bulk itself
    // is new on every render and would clear the selection right away.
    // Usage, print-status and print-bed filters only hide models, so the selection
    // cleanup for removed models does not cover them.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    filters.activeFolderId,
    // Also when the switch is flipped in the settings window: the models it hides leave the selection.
    filters.effectiveIncludeSubfolders,
    filters.activeTag,
    filters.query,
    filters.usage,
    filters.creator,
    filters.printStatus,
    filters.fileKind,
    filters.fitPrinterId,
    filters.printFilter,
    collections.activeCollection,
    collections.collectionsGalleryOpen,
  ]);

  // Unconfirmed (null) is treated as "no STEP support yet" - one skipped tick
  // for a real STEP-preview build is cheaper than a guaranteed failed attempt.
  const hasStepPreview = useHasStepPreview() ?? false;
  const splitParts = useMemo(() => splitPartIds(bundles, store.models), [bundles, store.models]);
  const snapshotIds = useMemo(
    () => snapshotQueue(store.models, store.pendingSnapshotIds, displayPreference, hasStepPreview, splitParts),
    [store.models, store.pendingSnapshotIds, displayPreference, hasStepPreview, splitParts],
  );

  const [snapshotRenderer, setSnapshotRenderer] = useState({ done: 0, generation: 0 });
  const contextRetries = useRef(new Set<string>());
  useEffect(() => {
    const pending = new Set(snapshotIds);
    for (const id of contextRetries.current) {
      if (!pending.has(id)) contextRetries.current.delete(id);
    }
  }, [snapshotIds]);
  useEffect(() => {
    const retries = contextRetries.current;
    return () => retries.clear();
  }, []);
  const advanceRenderer = (event: 'captured' | 'error' | 'contextlost') => {
    setSnapshotRenderer(state => nextRendererGeneration(state.done, state.generation, event));
  };
  const noWebGL = isWebGLUnavailable();
  useEffect(() => {
    // Also skip files imported after WebGL failed, without mounting a viewer.
    if (noWebGL && store.pendingSnapshotIds.length) store.skipSnapshots(store.pendingSnapshotIds);
  }, [noWebGL, store.pendingSnapshotIds, store.skipSnapshots]);

  // A copy from a server folder adds files, folders and tags just like the upload import does.
  const reloadAfterSourceImport = () => Promise.all([store.refreshFiles(), store.refreshFolders(), store.refreshTags()]);

  // The settings window (desktop) shows what only this window knows and asks it to do what only it can do.
  const settingsWindowFacts = useMemo(() => ({
    modelCount: store.models.length,
    folderCount: store.folders.length,
    cleanupScanning: cleanup.cleanupScanning,
    cleanupError: cleanup.cleanupError,
    sort: filters.sort,
    sortDirection: filters.sortDirection,
    importActive: fileImport.jobActive,
  }), [store.models.length, store.folders.length, cleanup.cleanupScanning, cleanup.cleanupError, filters.sort, filters.sortDirection, fileImport.jobActive]);
  const settingsWindowActions = {
    openPrinters: () => changeMainView('printers'),
    openTips: () => setTipsOpen(true),
    openWhatsNew: whatsNew.reopen,
    openCatalogSetup: () => setSetupDialogOpen(true),
    openSlicerInbox: slicerReports.openInbox,
    scanCatalogIssues: () => void cleanup.scanCatalogIssues(),
    checkSourceFolders: () => void sourceCheck.check(),
    catalogResetDone: finishCatalogReset,
    reload: () => window.location.reload(),
    setSort: filters.setSort,
    setSortDirection: filters.setSortDirection,
  };
  // A setting the settings window wrote that this window shows too (the Thingiverse entry in the rail).
  const readSettingsAgain = useCallback(() => {
    getThingiverseSettings().then(s => setThingiverseEnabled(s.enabled)).catch(e => console.error('Reading the Thingiverse setting failed', e));
  }, []);

  // The settings take the detail panel's place in the catalog and lie over the main area
  // elsewhere, so every view reaches them from the same gear in the rail.
  // The overview beside the content needs room, so the desktop panel always lies over the main area.
  const renderSettingsPanel = () => (
    <SettingsPanel
      onOpenWhatsNew={() => { if (web) closeSettings(); whatsNew.reopen(); }}
      onCheckSourceFolders={() => void sourceCheck.check()}
      onSourceFoldersImported={reloadAfterSourceImport}
      overlay
      page={web}
      onClose={closeSettings}
      onOpenPrinters={() => { setSettingsOpen(false); changeMainView('printers'); }}
      onThingiverseEnabledChange={setThingiverseEnabled}
      request={settingsRequest}
      section={settingsSection}
      entrySection={settingsEntry}
      onSectionChange={setSettingsSection}
      singleKeyShortcuts={singleKeyShortcuts}
      onSingleKeyShortcutsChange={setSingleKeyShortcuts}
      onOpenTips={() => { if (web) closeSettings(); setTipsOpen(true); }}
      themeSetting={setting}
      onThemeChange={setTheme}
      detailPanel={defaultDetailPanel}
      onDetailPanelChange={setDefaultDetailPanel}
      view={filters.view} onViewChange={filters.setView}
      sort={filters.sort} onSortChange={filters.setSort}
      sortDirection={filters.sortDirection} onSortDirectionChange={filters.setSortDirection}
      collapseBundles={collapseBundles} onCollapseBundlesChange={setCollapseBundles}
      includeSubfolders={filters.includeSubfolders} onIncludeSubfoldersChange={filters.setIncludeSubfolders}
      uiDensity={density}
      onUiDensityChange={setDensity}
      displayPreference={displayPreference}
      onDisplayPreferenceChange={setDisplayPreference}
      slicers={slicers}
      primarySlicerId={primaryId}
      onAddSlicer={addSlicer}
      addSlicerError={addSlicerError}
      onRemoveSlicer={removeSlicer}
      onSetPrimarySlicer={setPrimary}
      onScanCatalogIssues={cleanup.scanCatalogIssues}
      cleanupScanning={cleanup.cleanupScanning}
      cleanupError={cleanup.cleanupError}
      onExportCatalog={backup.exportCatalog}
      // The backend already uses the new catalog: full reload, otherwise actions
      // with stale IDs would hit the wrong records.
      onImportCatalog={() => backup.importCatalog(() => window.location.reload())}
      catalogBackupError={backup.catalogBackupError}
      onClearCatalogBackupError={backup.clearCatalogBackupError}
      catalogBaseDir={catalogBaseDir}
      catalogModelCount={store.models.length}
      catalogFolderCount={store.folders.length}
      onCatalogReset={finishCatalogReset}
      onOpenCatalogSetup={() => setSetupDialogOpen(true)}
      update={update}
    />
  );

  return (
    <ImportLockContext.Provider value={fileImport.jobActive}>
    <ExternalDragContext.Provider value={externalDrop.state}>
    <PlateOverviewContext.Provider value={openPlateOverview}>
    <AiAccessProvider>
    <SplitterNavigationContext.Provider value={import.meta.env.VITE_TARGET === 'web' ? undefined : openSplitterArea}>
    <PrintDataRereadProvider models={store.models} setModels={store.setModels}>
    <div
      className="h-screen flex flex-col bg-[var(--bg)] text-[var(--ink)] overflow-hidden"
      onMouseMoveCapture={(event) => { dragPointer.current = { x: event.clientX, y: event.clientY }; }}
      style={{ fontSize: 'var(--fs-body)', '--sidebar-width': mainView === 'printers' ? 'var(--pm-master-width)' : `${mainView === 'catalog' ? sidebarWidth.width : 0}px` } as CSSProperties}
    >
      {settingsWindowSupported() && <SettingsWindowHost facts={settingsWindowFacts} actions={settingsWindowActions} update={update} onBackendChange={readSettingsAgain} />}
      {import.meta.env.VITE_TARGET === 'web' && <WebBackgroundSnapshots ids={snapshotIds} noWebGL={noWebGL} capture={store.captureRenderSnapshot} skip={store.skipSnapshot} />}
      {import.meta.env.VITE_TARGET !== 'web' && !noWebGL && snapshotIds.length > 0 && (
        <BackgroundSnapshotRenderer
          key={snapshotRenderer.generation}
          fileId={snapshotIds[0]}
          onSnapshotCaptured={(fileId, base64) => {
            contextRetries.current.delete(fileId);
            store.captureRenderSnapshot(fileId, base64);
            advanceRenderer('captured');
          }}
          onError={(fileId) => {
            advanceRenderer('error');
            if (isWebGLUnavailable()) store.skipSnapshots(store.pendingSnapshotIds);
            else store.skipSnapshot(fileId);
          }}
          onContextLost={(fileId) => {
            // Retry a lost context once; repeated losses must not stall the queue.
            if (contextRetries.current.has(fileId)) store.skipSnapshot(fileId);
            else contextRetries.current.add(fileId);
            advanceRenderer('contextlost');
          }}
        />
      )}
      {whatsNew.versions.length > 0 && <WhatsNewDialog versions={whatsNew.versions} onClose={whatsNew.close} />}
      {tipsOpen && <KeyboardTipsDialog onClose={() => setTipsOpen(false)} />}
      <TestBuildBanner />
      <Header
        onDiskSyncScanned={store.refreshFolders}
        onDiskSyncApplied={result => { suggestions.notifyAdded(result.fileIds); return reloadAfterDiskSync(); }}
        detailPanel={detailPanel} onDetailPanelChange={setDetailPanel}
        onOpenWhatsNew={whatsNew.reopen}
        onOpenTips={() => setTipsOpen(true)}
        onOpenAiSettings={() => openSettings('aiAccess')}
        allFoldersCollapsed={allFoldersCollapsed}
        onToggleAllFolders={toggleAllFolders}
        detailOpen={detailModelId !== null}
        view={filters.view}
        onViewChange={filters.setView}
        sort={filters.sort}
        onSortChange={filters.setSort}
        sortDirection={filters.sortDirection}
        onSortDirectionChange={filters.setSortDirection}
        hideSortControl={collections.activeCollection !== null || filters.toolView !== null}
        initialLoading={store.initialLoading}
        count={filters.filtered.length}
        importTargetName={catalogBaseDir ? store.folders.find(f => f.id === filters.activeFolderId)?.name ?? catalogBaseDir : undefined}
        importTargetIsRoot={filters.activeFolderId === 'all'}
        onImportFiles={import.meta.env.VITE_TARGET === 'web' ? () => setWebImportOpen(true) : fileImport.importFiles}
        onImportFolder={fileImport.importFolder}
        onImportFolderContents={fileImport.importFolderContents}
        onCheckSourceFolders={() => void sourceCheck.check()}
        mainView={mainView}
        folderScope={folderScope}
      />

      {import.meta.env.VITE_TARGET === 'web' && <WebImport refreshKey={uploadRefreshKey} open={webImportOpen} onClose={() => setWebImportOpen(false)} onImported={() => Promise.all([store.refreshFiles(), store.refreshFolders(), store.refreshTags()])} />}
      <NetworkFilesystemWarning />
      <div className="flex-1 flex flex-row min-h-0">
        <Rail
          mainView={mainView}
          onMainViewChange={changeMainView}
          trashCount={store.trashModels.length}
          settingsOpen={settingsOpen}
          onSettingsOpenChange={open => { if (open) openSettings(); else setSettingsOpen(false); }}
          thingiverseEnabled={thingiverseAllowed}
          splitterEnabled={!web}
        />
        <div className="relative flex-1 min-w-0 flex flex-col min-h-0">
          {mainView === 'downloads' && container ? (
            <DownloadSlicerView />
          ) : mainView === 'trash' ? (
            <TrashView
              trashModels={store.trashModels}
              selectedId={store.selectedId}
              onSelect={store.selectModel}
              view={filters.view}
              confirmEmptyTrash={confirmEmptyTrash}
              onConfirmEmptyTrashChange={setConfirmEmptyTrash}
              onEmptyTrash={() => store.emptyTrashAction().then(() => setConfirmEmptyTrash(false))}
              onRestore={store.restoreModel}
              onRestoreAll={web ? undefined : () => dragDrop.restoreFromTrash(store.trashModels.map(model => model.id))}
              onDeletePermanently={store.deleteModelPermanently}
              displayPreference={displayPreference}
              bundles={bundles}
            />
          ) : mainView === 'catalog' ? (
            <CatalogWorkspace onRenameTag={store.renameTag} onMergeTags={store.mergeTags} onDeleteTag={store.deleteTag} surfaceActions={{
              onImport: import.meta.env.VITE_TARGET === 'web' ? () => setWebImportOpen(true) : fileImport.importFiles,
              onViewChange: filters.setView, onSortChange: filters.setSort, onSortDirectionChange: filters.setSortDirection,
            }} detailPanel={detailPanel} settingsPanel={settingsOpen ? renderSettingsPanel : undefined} onCloseDetails={() => store.setSelectedId(null)} printerRefreshKey={String(printerLink.refreshKey)}
              onOpenTips={() => setTipsOpen(true)}
              catalogKey={catalogBaseDir}
              onNavigateDetail={navigateDetail}
              importRow={<>
                {fileImport.progress && fileImport.meta && <ImportProgressRow
                  key={fileImport.jobId}
                  progress={fileImport.progress}
                  meta={fileImport.meta}
                  result={fileImport.result?.jobId === fileImport.jobId ? fileImport.result : null}
                  queued={fileImport.queued}
                  onCancel={fileImport.cancel}
                  onDismiss={fileImport.dismiss}
                  onSelectModel={setDetailModelId}
                  onShowNew={showRecentlyAdded}
                />}
                {fileImport.error && <div role="alert"><ErrorText error={fileImport.error} /></div>}
                {externalDrop.rejected && <DropRejectedNotice target={externalDrop.rejected} onDismiss={externalDrop.dismissRejected} />}
              </>}
              expansion={expansion}
              sidebarWidth={sidebarWidth}
              allFoldersCollapsed={allFoldersCollapsed}
              onToggleAllFolders={toggleAllFolders}
              onClearFilters={clearCatalogFilters}
              query={filters.query}
              setQuery={filters.setQuery}
              setActiveCollection={collections.setActiveCollection}
              setCollectionsGalleryOpen={collections.setCollectionsGalleryOpen}
              queue={filters.queue}
              reorderQueue={store.reorderQueue}
              removeFromQueue={store.removeFromQueue}
              selectModel={store.selectModel}
              folders={store.folders}
              initialLoading={store.initialLoading}
              initialLoadFailed={store.initialLoadFailed}
              models={store.models}
              activeFolderId={filters.activeFolderId}
              setActiveFolderId={filters.setActiveFolderId}
              onCreateFolder={dragDrop.onCreateFolder}
              draggedFileId={dragDrop.draggedFileId}
              draggedFileFolderId={dragDrop.draggedFilesFolderId}
              draggedFileCount={dragDrop.draggedFileIds.length}
              dragOverCollectionId={dragDrop.dragOverCollectionId}
              handleCollectionMouseEnter={dragDrop.handleCollectionMouseEnter}
              handleCollectionMouseLeave={dragDrop.handleCollectionMouseLeave}
              dragOverFolderId={dragDrop.dragOverFolderId}
              draggedFolderId={dragDrop.draggedFolderId}
              handleFolderMouseEnter={dragDrop.handleFolderMouseEnter}
              handleFolderMouseLeave={dragDrop.handleFolderMouseLeave}
              onDragFolderStart={dragDrop.onDragFolderStart}
              collapsedFolders={collapsedFolders}
              tags={store.tags}
              activeTag={filters.activeTag}
              setActiveTag={filters.setActiveTag}
              collections={collections.collections}
              activeCollection={collections.activeCollection}
              collectionsGalleryOpen={collections.collectionsGalleryOpen}
              createCollection={collections.createCollection}
              renameCollection={collections.renameCollection}
              deleteCollection={collections.deleteCollection}
              detailModel={detailModel}
              selectedForBulk={bulk.selectedForBulk}
              confirmBulkDelete={bulk.confirmBulkDelete}
              setConfirmBulkDelete={setConfirmBulkDelete}
              bulkDelete={bulk.bulkDelete}
              onBulkMove={web ? undefined : () => openMoveDialog([...bulk.selectedForBulk], document.activeElement as HTMLElement | null)}
              bulkRemove={(password) => removeCatalogModels(Array.from(bulk.selectedForBulk), password)}
              onCatalogRemoved={onFolderRemoved}
              onFolderRenamed={onFolderRenamed}
              onFolderTrashed={onFolderTrashed}
              onDateRenamed={onDateRenamed}
              onRemoveModelFromCatalog={(id) => removeCatalogModels([id])}
              selectAllVisible={() => bulk.selectAllVisible(selectAllTargetIds())}
              clearBulkSelection={bulk.clearBulkSelection}
              bulkAddToQueue={bulk.bulkAddToQueue}
              addToCollectionMenuOpen={bulk.addToCollectionMenuOpen}
              setAddToCollectionMenuOpen={bulk.setAddToCollectionMenuOpen}
              bulkAddToCollection={bulk.bulkAddToCollectionAction}
              bulkRemoveFromCollection={bulk.bulkRemoveFromCollectionAction}
              bulkSetPrintStatus={bulk.bulkSetPrintStatus}
              addTagMenuOpen={bulk.addTagMenuOpen}
              setAddTagMenuOpen={bulk.setAddTagMenuOpen}
              tagDraft={bulk.tagDraft}
              setTagDraft={bulk.setTagDraft}
              bulkAddTag={bulk.bulkAddTagAction}
              removeTagMenuOpen={bulk.removeTagMenuOpen}
              setRemoveTagMenuOpen={bulk.setRemoveTagMenuOpen}
              tagsInAllSelection={bulk.tagsInAllSelection}
              tagsInSelection={bulk.tagsInSelection}
              bulkRemoveTag={bulk.bulkRemoveTagAction}
              taggedSelectedCount={bulk.taggedSelectedCount}
              taggedSelectedKey={bulk.taggedSelectedKey}
              bulkRemoveAllTags={bulk.bulkRemoveAllTagsAction}
              setDetailModelId={setDetailModelId}
              addTag={store.addTag}
              removeTag={store.removeTag}
              deleteModel={(id) => void trashModels([id])}
              togglePrintStatus={store.togglePrintStatus}
              toggleFavorite={store.toggleFavorite}
              addToQueue={store.addToQueue}
              uploadCustomImage={store.uploadCustomImage}
              captureRenderSnapshot={store.captureRenderSnapshot}
              setModelSourceUrl={store.setModelSourceUrl}
              setModelLicenses={store.setModelLicenses}
              setModelCreators={store.setModelCreators}
              printStatus={filters.printStatus}
              setPrintStatus={filters.setPrintStatus}
              fileKind={filters.fileKind}
              setFileKind={filters.setFileKind}
              usage={filters.usage}
              setUsage={filters.setUsage}
              creatorFilter={filters.creator}
              setCreatorFilter={filters.setCreator}
              printers={printers.printers}
              fitPrinterId={filters.fitPrinterId}
              setFitPrinterId={filters.setFitPrinterId}
              printFilter={filters.printFilter}
              setPrintFilter={filters.setPrintFilter}
              printNotice={printNotice}
              openInSlicer={slicerLauncher.openInSlicer}
              rescanMetadata={store.rescanMetadata}
              addModelToCollection={collections.addModelToCollection}
              slicers={slicers}
              slicerError={slicerLauncher.slicerError}
              rescanFeedback={store.rescanFeedback}
              displayPreference={displayPreference}
              view={filters.view}
              sort={filters.sort}
              sortDirection={filters.sortDirection}
              bundles={bundles}
              collapseBundles={collapseBundles}
              setCollapseBundles={setCollapseBundles}
              bundleActions={toolbarBundleActions}
              selectedBundleCount={collapseBundles ? bundleActions.state.covered.length : 0}
              bundleView={bundleView}
              filtered={displayedModels}
              collectionLoading={collections.collectionLoading}
              selectedId={store.selectedId}
              setContextMenu={setContextMenu}
              toggleBulkSelect={bulk.toggleBulkSelect}
              reorderCollection={collections.reorderCollection}
              onDragFileStart={dragDrop.onDragFileStart}
              selected={selected}
              toolView={filters.toolView}
              setToolView={filters.setToolView}
              onRemoveDuplicates={removeDuplicates}
              onOpenPrintDataReread={() => openSettings('printData')}
              onOpenCleanup={() => void cleanup.scanCatalogIssues()}
              cleanupScanning={cleanup.cleanupScanning}
              cleanupError={cleanup.cleanupError}
              bundleSuggestionCount={suggestions.open.length}
              onOpenBundleSuggestions={suggestions.openDialog}
            />
          ) : mainView === 'splitter' ? (
            <SplitterView models={store.models} folders={store.folders} initialModel={splitterPreselect} aiMarker={splitterAi} leaveGuardRef={splitterLeaveGuard}
              onOpenInSlicer={slicerLauncher.openManyInSlicer}
              onShowInCatalog={fileIds => { const id = fileIds[0] ?? null; changeMainView('catalog'); store.setSelectedId(id); setDetailModelId(previous => (previous && id ? id : null)); }}
              onSaved={saved => { if (saved.imported) store.mergeSavedParts(saved.imported); refreshBundles().catch(error => console.error('[bundles] refresh failed:', error)); }} />
          ) : mainView === 'thingiverse' ? (
            <ThingiverseView onOpenSettings={() => openSettings('thingiverse')} />
          ) : mainView === 'printers' ? (
            <PrinterManagerView printers={printers} printerLink={printerLink} printerId={printerContext.printerId}
              onMaterial={context => changeMainView('filament', context)} />
          ) : (
            <FilamentView printerLink={printerLink} printers={printers} onCatalogChanged={store.refreshFiles}
              printerContext={printerContext} onPrinterManager={printerId => changeMainView('printers', { printerId })} />
          )}

          {settingsOpen && mainView !== 'catalog' && renderSettingsPanel()}

          {contextMenu && contextModel && contextBundle && (
            <BundleContextMenu
              x={contextMenu.x} y={contextMenu.y}
              count={contextBundleModels.length}
              allPrinted={contextBundleModels.every(model => model.printStatus === 'printed')}
              allFavorite={contextBundleModels.every(model => model.favorite)}
              queueChoice={contextBundle.kind === 'variants'}
              canDelete={canManageFiles() && !web}
              onClose={() => setContextMenu(null)}
              onEdit={() => bundleActions.openDialog({ mode: 'edit', bundleId: contextBundle.id }, tileOf(contextModel.id))}
              onTogglePrinted={() => {
                const printed = contextBundleModels.every(model => model.printStatus === 'printed');
                for (const model of contextBundleModels) if ((model.printStatus === 'printed') === printed) void store.togglePrintStatus(model.id);
              }}
              onQueueAll={() => {
                // Variants are alternatives: the panel asks which one, so the card has to be open.
                if (contextBundle.kind === 'variants') {
                  store.setSelectedId(contextMenu.modelId);
                  setQueueAskBundleId(contextBundle.id);
                  return;
                }
                for (const model of contextBundleModels) if (model.queuePosition === null) void store.addToQueue(model.id);
              }}
              onToggleFavorite={() => {
                const favorite = contextBundleModels.every(model => model.favorite);
                for (const model of contextBundleModels) if (model.favorite === favorite) void store.toggleFavorite(model.id);
              }}
              onDissolve={() => void bundleActions.dissolve([contextBundle.id])}
              onOpenInSlicer={container || web ? undefined : () => slicerLauncher.openManyInSlicer(contextBundleModels.filter(model => !isSlicedOutput(model)).map(model => model.id))}
              onMove={web || !canManageFiles() ? undefined : () => openMoveDialog(bundleMenuIds, tileOf(contextModel.id))}
              autoMove={contextMenu.initialView === 'move'}
              moveFileIds={web && canManageFiles() ? bundleMenuIds : undefined}
              selectionCount={bundleMenuIds.length > contextBundleModels.length ? bundleMenuIds.length : undefined}
              organize={{
                collections: collections.collections,
                onCollection: id => collections.bulkAddToCollection(bundleMenuIds, id),
                onLicense: license => store.setModelLicenses(bundleMenuIds, license),
                onCreator: creator => store.setModelCreators(bundleMenuIds, creator),
              }}
              name={contextBundle.name}
              onDelete={() => bundleActions.askDeleteBundle(contextBundle, tileOf(contextModel.id))}
            />
          )}
          {contextMenu && contextModel && !contextBundle && (
            <ContextMenu
              key={`${contextMenu.modelId}:${contextMenu.initialView ?? 'menu'}`}
              initialView={contextMenu.initialView}
              x={contextMenu.x}
              y={contextMenu.y}
              onClose={() => setContextMenu(null)}
              fileIds={contextFileIds}
              favorite={selectionState(contextModels.map(model => model.favorite))}
              onToggleFavorite={() => runModelSelection(contextModels.filter(model => model.favorite === contextModels.every(model => model.favorite)), model => store.toggleFavorite(model.id))}
              onOpenInSlicer={() => slicerLauncher.openManyInSlicer(contextModels.filter(model => !isSlicedOutput(model)).map(model => model.id))}
              onOpenPlateOverview={contextPlateModels.length ? () => {
                setPendingPlateIds(contextPlateModels.slice(1).map(model => model.id)); openPlateOverview(contextPlateModels[0].id);
              } : undefined}
              onOpenSplitter={contextModels.length === 1 ? () => openSplitterArea({ id: contextModels[0].id, name: contextModels[0].name }) : undefined}
              onOpenSplitterAi={contextModels[0] && canSplitWithAi(contextModels.length, modelFileType(contextModels[0])) ? () => {
                const model = contextModels[0];
                void offerAiModel(model.id).catch(() => { /* The splitter offers the open model itself as well. */ });
                openSplitterArea({ id: model.id, name: model.name }, { ai: true });
              } : undefined}
              onSaveAsStl={contextStlModels.length ? () => {
                const models = contextStlModels.map(model => ({ id: model.id, name: model.name, fileType: modelFileType(model) }));
                setPendingStlModels(models.slice(1)); setStlExportModel(models[0]);
              } : undefined}
              stlModel={contextStlModels.find(model => ['step', 'stp'].includes(modelFileType(model))) ?? contextStlModels[0] ?? contextModel}
              onDelete={() => trashModels(contextFileIds)}
              onRemove={(password) => removeCatalogModels(contextFileIds, password)}
              inQueue={selectionState(contextModels.map(model => model.queuePosition !== null))}
              onToggleQueue={() => {
                const queued = contextModels.every(model => model.queuePosition !== null);
                return runModelSelection(contextModels.filter(model => (model.queuePosition !== null) === queued), model => queued ? store.removeFromQueue(model.id) : store.addToQueue(model.id));
              }}
              printed={selectionState(contextModels.map(model => model.printStatus === 'printed'))}
              onTogglePrintStatus={() => runModelSelection(contextModels.filter(model => (model.printStatus === 'printed') === contextModels.every(model => model.printStatus === 'printed')), model => store.togglePrintStatus(model.id))}
              organize={{
                tags: [...new Set(contextModels.flatMap(model => model.tags))].sort(),
                allTags: store.tags.map(tag => tag.label),
                sharedTags: contextModels.reduce<string[]>((shared, model) => shared.filter(tag => model.tags.includes(tag)), contextModels[0]?.tags ?? []),
                collections: collections.collections,
                onAddTag: tag => runModelSelection(contextFileIds, id => store.addTag(id, tag)),
                onRemoveTag: tag => runModelSelection(contextFileIds, id => store.removeTag(id, tag)),
                onCollection: id => collections.bulkAddToCollection(contextFileIds, id),
                onUncollect: collections.activeCollection ? () => collections.bulkRemoveFromCollection(contextFileIds) : undefined,
                onLicense: license => store.setModelLicenses(contextFileIds, license),
                onCreator: creator => store.setModelCreators(contextFileIds, creator),
              }}
              fileId={contextModel.id}
              currentName={contextModel.name}
              onRename={(name) => store.renameFile(contextModel.id, name)}
              onMove={web ? undefined : () => openMoveDialog(
                bulk.selectedForBulk.has(contextModel.id) ? [...bulk.selectedForBulk] : [contextModel.id], tileOf(contextModel.id))}
              bundleActions={{
                onCreate: contextFileIds.length >= MIN_BUNDLE_MEMBERS ? () => bundleActions.openDialog({ mode: 'create', fileIds: contextFileIds }, tileOf(contextModel.id)) : undefined,
                onAddTo: bundles.length > 0 ? () => bundleActions.openDialog({ mode: 'add', fileIds: contextFileIds, targetId: null }, tileOf(contextModel.id)) : undefined,
                onRemove: contextBundledIds.length > 0 ? () => void bundleActions.remove(contextBundledIds) : undefined,
              }}
            />
          )}

          {openFiles && <OpenFilesDialog requests={openFiles}
            nameOfCatalogFile={id => store.models.find(m => m.id === id)?.name}
            onAdd={files => {
              setOpenFiles(null);
              // The sources stay valid until every start has been handed to the backend.
              void (async () => { for (const file of files) await fileImport.importExternal(file.sourceId); })()
                .finally(() => closeOpenFiles(files, true));
            }}
            onClose={() => closeOpenFiles(openFiles.filter((r): r is ExternalRequest => r.kind === 'external'), true)} />}

          {stlExportModel && <StlExportDialog key={stlExportModel.id} model={stlExportModel} onClose={() => { setStlExportModel(null); setPendingStlModels([]); }} onFinished={() => { setStlExportModel(pendingStlModels[0] ?? null); setPendingStlModels(pendingStlModels.slice(1)); }} />}

          {plateOverviewModel && (
            <PlateOverviewDialog key={plateOverviewModel.id} model={plateOverviewModel}
              onClose={() => { setPlateOverviewId(null); setPendingPlateIds([]); }} onFinished={() => { setPlateOverviewId(pendingPlateIds[0] ?? null); setPendingPlateIds(pendingPlateIds.slice(1)); }} onReread={(id) => void store.rescanMetadata(id)} />
          )}

          {fileImport.pendingArchives && (
            <ArchiveImportDialog
              archives={fileImport.pendingArchives}
              defaultTargetDir={archiveTargetDefault}
              onCancel={fileImport.cancelArchives}
              onStart={fileImport.startArchives}
            />
          )}

          {sourceCheck.dialogOpen && (
            <SourceFilesDialog
              scans={sourceCheck.scans}
              onClose={sourceCheck.closeDialog}
              onImport={fileImport.importSourceFiles}
              onImported={reloadAfterSourceImport}
              onReject={rejectSourceFiles}
              onRescan={sourceCheck.rescan}
            />
          )}

          {!web && slicerReports.inboxOpen && <SlicerReportInbox models={store.models} onImportReport={fileImport.importReport} />}

          {!web && <StorageSlowNotice />}
          <NoticeStack>
            {!web && <PrintTechnologyPrompt firstRun={firstRunRef.current} wait={setupDialogOpen || !upgradeNoticeSettled || !whatsNew.settled || whatsNew.versions.length > 0}
              onSettled={() => setPrintTechnologySettled(true)} onChoose={() => openSettings('printMethod')} />}
            {!web && <SlicerReportNotice />}
            {(fileImport.unreachableSources?.length > 0 || fileImport.emptySources?.length > 0) && <SourceFolderNotice notice={{ kind: 'disconnected', paths: fileImport.unreachableSources, empty: fileImport.emptySources }} onView={sourceCheck.openDialog} onClose={fileImport.dismissUnreachableSources} />}
            {sourceCheck.notice && <SourceFolderNotice notice={sourceCheck.notice} onView={sourceCheck.openDialog} onClose={sourceCheck.dismissNotice} />}
            {fileImport.importBanner && (
              <ImportSummaryBanner
                imported={fileImport.importBanner.imported}
                duplicates={fileImport.importBanner.duplicates}
                skipped={fileImport.importBanner.skipped}
                otherFilesExtracted={fileImport.importBanner.otherFilesExtracted}
                companionsAssigned={fileImport.importBanner.companionsAssigned}
                companionsIgnored={fileImport.importBanner.companionsIgnored}
                jobHasProblems={fileImport.importBanner.jobHasProblems}
                onClose={fileImport.dismissImportBanner}
                onShowNew={showRecentlyAdded}
              />
            )}

            <BundleSuggestionHint count={suggestions.noticeCount}
              // The notice disappears on opening, so the focus returns to the catalog instead of to its button.
              onView={() => suggestions.openDialog(document.querySelector<HTMLElement>('[data-catalog-main]'))}
              onClose={() => { suggestions.dismissNotice(); setTimeout(() => document.querySelector<HTMLElement>('[data-catalog-main]')?.focus(), 0); }} />
            <BulkDeleteFailureBanner names={bulk.deleteFailures} onClose={bulk.dismissDeleteFailures} />
            <BulkDeleteFailureBanner message="bulkRemoveAllTagsFailed" names={bulk.tagRemoveFailures} onClose={bulk.dismissTagRemoveFailures} />
            <SlicerManyErrorNotice error={slicerLauncher.manyError} onClose={slicerLauncher.dismissManyError} />
            <StartSyncBanner notice={startSync.notice} onView={() => { startSync.dismiss(); requestDiskSync(); }} onClose={() => { startSync.dismiss(); setTimeout(() => document.querySelector<HTMLElement>('[data-catalog-main]')?.focus(), 0); }} />
            <DateRenameBanner outcome={dateRenameOutcome} onClose={dismissDateRenameNotice} />
            <RemovalBackupNotice />
            <UnreachableRemovalDialog />
            <UpdateToast view={update} />
            {mainView === 'catalog' && <DragDropTip modelCount={store.models.length} folderCount={store.folders.length} />}
          </NoticeStack>

          {!web && <UpgradeNoticeDialog wait={setupDialogOpen} onSettled={() => setUpgradeNoticeSettled(true)} />}
          {!web && <TrayLabelSync />}
          {!web && <LinuxMenuPrompt wait={setupDialogOpen || !upgradeNoticeSettled || !whatsNew.settled || !printTechnologySettled || whatsNew.versions.length > 0} onSettled={() => setLinuxMenuSettled(true)} />}

          {cleanup.cleanupDialogOpen && cleanup.cleanupIssues && (
            <CatalogCleanupDialog
              issues={cleanup.cleanupIssues}
              onClose={cleanup.closeCleanupDialog}
              onDelete={(fileIds) => cleanup.deleteSelectedCleanupFiles(fileIds, store.refetchAfterPartialDelete)}
              error={cleanup.cleanupError}
              notice={cleanup.cleanupNotice}
              returnFocus={cleanup.cleanupOpener}
            />
          )}

          {dragOut.hint && <DragOutToast hint={dragOut.hint} onDone={dragOut.dismissHint} onSettings={() => openSettings('dragOut')} />}
          {draggedModel && <DragGhost initialPosition={dragPointer.current} key={draggedModel.id} count={dragDrop.draggedFileIds.length} name={draggedModel.name} image={resolveDisplayImage(draggedModel, displayPreference, draggedImages.get(draggedModel.id))} />}
          {dragDrop.moveToast && (
            <MoveToast
              collection={dragDrop.moveToast.collection}
              from={dragDrop.moveToast.from}
              to={dragDrop.moveToast.to}
              error={dragDrop.moveToast.error}
              blocked={dragDrop.moveToast.blocked}
              failure={dragDrop.moveToast.failure}
              batch={dragDrop.moveToast.batch}
              trashed={dragDrop.moveToast.trashed}
              undo={dragDrop.moveToast.undo}
              onUndo={dragDrop.moveToast.canUndo && !fileImport.jobActive ? () => {
                // The button is about to disappear; park focus in the catalog instead of losing it.
                focusCatalogMain();
                void dragDrop.undo();
              } : undefined}
              onDone={dragDrop.dismissMoveToast}
            />
          )}
          {moveDialog && (
            <MoveTargetDialog count={moveDialog.ids.length} folders={store.folders} returnFocus={moveReturnFocus}
              onCancel={() => setMoveDialog(null)} onMove={(folderId) => void confirmMove(folderId)} />
          )}
          {renameToast && <RenameToast from={renameToast.from} to={renameToast.to} count={renameToast.count} onDone={dismissRenameToast}
            onUndo={web || fileImport.jobActive ? undefined : () => { focusCatalogMain(); dismissRenameToast(); void dragDrop.undo(); }} />}
          {trashToast && <FolderTrashToast result={trashToast} onDone={dismissTrashToast}
            onUndo={fileImport.jobActive || !trashToast.trashedFileIds?.length ? undefined : () => { focusCatalogMain(); dismissTrashToast(); void dragDrop.undo(); }} />}
          {bundleActions.toast && <BundleToast text={bundleActions.toast.text} onUndo={bundleActions.undoable ? bundleActions.runUndo : undefined} onDone={bundleActions.dismissToast} />}
          {bundleActions.dialog && (
            <BundleDialog request={bundleActions.dialog} models={store.models} bundles={bundles} returnFocus={bundleActions.returnFocus}
              onClose={bundleActions.closeDialog} onCreate={bundleActions.create} onAdd={bundleActions.add} onSaveEdit={bundleActions.saveEdit} />
          )}
          {suggestions.dialogOpen && (
            <BundleSuggestionsDialog open={suggestions.open} dismissed={suggestions.dismissed} models={store.models} folders={store.folders}
              hint={suggestions.hint} onHintChange={suggestions.setHint} onDismiss={suggestions.dismiss} onRestore={suggestions.restore}
              onBundle={bundleActions.createSuggested} onClose={suggestions.closeDialog} returnFocus={suggestions.returnFocus} />
          )}
          {bundleActions.deleteChoice && (
            <BundleDeleteChoiceDialog bundleNames={bundleActions.deleteNames.bundles} fileNames={bundleActions.deleteNames.files}
              returnFocus={bundleActions.returnFocus} onClose={bundleActions.closeDeleteChoice}
              onDissolve={bundleActions.dissolveCovered}
              // The web version keeps its own confirmation (with the password prompt) for the trash.
              onTrash={async () => { if (web) bulk.setConfirmBulkDelete(true); else await bulk.bulkDelete(); }} />
          )}
          {slicerLauncher.slicerConfirm && (
            <SlicerEachConfirmDialog count={slicerLauncher.slicerConfirm.count} slicerName={slicerLauncher.slicerConfirm.slicerName}
              oneStart={slicerLauncher.slicerConfirm.oneStart}
              onConfirm={slicerLauncher.confirmMany} onCancel={slicerLauncher.cancelMany} />
          )}
        </div>
      </div>
      {setupDialogOpen && (
        <CatalogSetupDialog
          onClose={() => setSetupDialogOpen(false)}
          onLater={() => {
            markSetupSeen();
            setSetupDialogOpen(false);
          }}
          onImported={(result) => {
            markSetupSeen();
            fileImport.mergeImported(result);
          }}
          onBaseDirSet={(path) => {
            setCatalogBaseDir(path);
            markSetupSeen();
          }}
        />
      )}
    </div>
    </PrintDataRereadProvider>
    </SplitterNavigationContext.Provider>
    </AiAccessProvider>
    </PlateOverviewContext.Provider>
    </ExternalDragContext.Provider>
    </ImportLockContext.Provider>
  );
}
