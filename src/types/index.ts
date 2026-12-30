export type Origin = 'local';

export type SyncStatus = 'local-only';

export interface FilamentUsage {
  type: string;
  color: string | null;
  usedG: number;
  usedM: number;
}

export interface PlateFilamentUsage {
  plateIndex: number;
  weightG: number;
  filaments: FilamentUsage[];
}

export interface SliceInfo {
  totalWeightG: number;
  plates: PlateFilamentUsage[];
}

/** A value reduced over several plates: one number, "several different ones" or unknown (`value` null, not mixed). */
export interface MixedValue {
  value: number | null;
  mixed: boolean;
}

export interface PlatePrintInfo {
  plateIndex: number;
  name: string | null;
  /** Estimated print time; null when the file does not give one. Never the first-layer time. */
  printSeconds: number | null;
  /** Time of the first layer only, never a print time. */
  firstLayerSeconds: number | null;
  plateBedType: string | null;
}

export type PrintSliceState = 'sliced' | 'no_slice_data' | 'not_recognized' | 'unreadable';

/** What the slicer stored in a 3MF besides the filament usage (`PrintInfoDto`). */
export interface PrintInfo {
  sliceState: PrintSliceState;
  settingsState: 'read' | 'missing' | 'unreadable' | 'not_attempted';
  /** False when an older (or newer) reader wrote the row: treat it as not read yet and show no values. */
  readerCurrent: boolean;
  readAt: string;
  printerModel: string | null;
  bedType: string | null;
  layerHeightMm: number | null;
  nozzleMm: MixedValue;
  bedTempC: MixedValue;
  nozzleTempC: MixedValue;
  plates: PlatePrintInfo[];
  /** Distinct `#rrggbb` colors of the used filaments or extruders; empty = none known. */
  filamentColors: string[];
}

/**
 * The few print facts the filter and the card extra need (`printFacts` of `list_file_summaries`).
 * Absent field = not known; never 0. Mirrors `PrintFactsDto`: false flags are left out.
 */
export interface PrintFacts {
  printerModel?: string;
  layerHeightMm?: number;
  /** Absent for a mixed or unknown nozzle. */
  nozzleMm?: number;
  nozzleMixed?: true;
  /** Rows of the plate table (0 = none stored). */
  plateCount: number;
  /** Sum of the known plate times. */
  printSeconds?: number;
  /** True when every plate has a time, so `printSeconds` is the whole print time. */
  printSecondsComplete?: true;
  /** `#rrggbb` */
  colors?: string[];
}

/** One plate of `read_plate_overview`. A left-out field means "not given", never 0. */
export interface PlateOverviewRow {
  plateIndex: number;
  /** Number of `<model_instance>` of the plate. */
  objectCount?: number;
  /** `data:image/png;base64,...`, only when previews were asked for and the picture passed the checks. */
  preview?: string;
}

export interface PlateOverview {
  plates: PlateOverviewRow[];
}

/** `none` = not a 3MF; `unread` = 3MF without a row or with a row of another reader version. */
export type PrintDataState = 'none' | 'unread' | PrintSliceState;

export interface CostEstimate {
  totalCost: number | null;
  hasUnpricedFilaments: boolean;
}

export interface ModelImages {
  id: string;
  thumbnailImage: string | null;
  renderSnapshotImage: string | null;
  customImage: string | null;
  /** Web only: left out because the answer hit its size budget; request it again. */
  deferred?: boolean;
}

export interface PlateDimensions {
  number: number;
  name: string | null;
  dimensionsMm: [number, number, number];
}

export interface ModelFile {
  /** Catalog file type ('3mf', 'stl', 'stp', 'obj', 'gcode', 'resin'); absent on models loaded in full. */
  fileType?: string;
  /** What the list knows about the print data; absent on models loaded in full (derive it with `printDataStateOf`). */
  printDataState?: PrintDataState;
  /** Print facts of the list; absent on models loaded in full (derive them with `printFactsOf`) and for files without usable print data. */
  printFacts?: PrintFacts;
  license: string | null;
  hasThumbnail?: boolean;
  hasRenderSnapshot?: boolean;
  id: string;
  name: string;
  path: string;
  folderId: string;
  tags: string[];
  origin: Origin;
  sync: SyncStatus;
  dimensionsMm: [number, number, number] | null;
  plateDimensions?: PlateDimensions[] | null;
  volumeCm3: number | null;
  objectCount: number | null;
  plateCount: number | null;
  materials: { name: string; displayColor: string | null }[];
  fileSizeBytes: number;
  importedAt: string;
  fileModifiedAt: string | null;
  printStatus: 'not_printed' | 'printed';
  estimatedWeightG: number | null;
  weightSource: 'slicer' | 'estimated';
  sliceInfo: SliceInfo | null;
  /** Null for non-3MF files, for a 3MF without a stored row and while only the list summary is loaded (`summaryOnly`). */
  printInfo: PrintInfo | null;
  costEstimate: CostEstimate | null;
  lastViewedAt: string | null;
  contentHash: string | null;
  creator: string | null;
  customImage: string | null;
  thumbnailImage: string | null;
  renderSnapshotImage: string | null;
  sourceUrl: string | null;
  /** Stable lowercase key such as 'makerworld'; null when the file does not prove its origin. */
  sourcePlatform: string | null;
  sourceModelId: string | null;
  sourceProfileId: string | null;
  queuePosition: number | null;
  favorite: boolean;
  desktopTrash?: boolean;
  /** Only in the trash: removed from the catalog without a trash copy, the file still lies where it was. */
  keptOnDisk?: boolean;
  deletedAt: string | null;
  /**
   * Set while this record only carries the list summary (fields such as
   * `sliceInfo` are placeholders until the full record is loaded). Absent on
   * full records, so UI that must tell "not loaded yet" from "really empty" can ask.
   */
  summaryOnly?: boolean;
}

/**
 * Slim projection of `ModelFile` for grid and list
 * (`list_file_summaries`), without the fields only the detail page needs
 * (e.g. `customImage`, `sliceInfo`). `listFilesByIds([id])`
 * loads the full data on selection.
 */
export interface ModelFileSummary {
  plateCount?: number | null;
  license: string | null;
  /** Stable lowercase key such as 'makerworld'; null when the file does not prove its origin. */
  sourcePlatform: string | null;
  sourceModelId: string | null;
  sourceProfileId: string | null;
  id: string;
  name: string;
  path: string;
  folderId: string;
  fileType: string;
  materials: ModelFile['materials'];
  estimatedWeightG: number | null;
  weightSource: ModelFile['weightSource'];
  fileSizeBytes: number;
  dimensionsMm: [number, number, number] | null;
  plateDimensions?: PlateDimensions[] | null;
  volumeCm3: number | null;
  objectCount: number | null;
  importedAt: string;
  fileModifiedAt: string | null;
  printStatus: 'not_printed' | 'printed';
  favorite: boolean;
  queuePosition: number | null;
  hasThumbnail: boolean;
  hasRenderSnapshot: boolean;
  creator: string | null;
  lastViewedAt: string | null;
  contentHash: string | null;
  printDataState: PrintDataState;
  printFacts?: PrintFacts;
}

export interface Folder {
  id: string;
  name: string;
  path: string;
  parentId: string | null;
  count: number;
  /** The directory is gone from disk (false when unknown, e.g. root not readable). */
  missing?: boolean;
  /** Web server: files may be moved into this folder (false for protected ones; absent = unknown, allowed). */
  moveTarget?: boolean;
}

export interface FolderTrashSummary {
  name: string;
  subfolderCount: number;
  modelCount: number;
  /** Files on disk the catalog does not know; only counted, never touched. */
  otherFileCount: number;
  /** The count stopped at its limit, so it means "at least". */
  otherFileCountTruncated: boolean;
  isCatalogRootOrAncestor: boolean;
}

export interface FolderTrashFailure {
  fileId: string;
  path: string;
  reason: string;
}

export interface FolderTrashResult {
  trashedModelCount: number;
  /** The models that went to the trash, for "Undo". */
  trashedFileIds?: string[];
  failed: FolderTrashFailure[];
  removedFolderCount: number;
  /** Folders of the tree that still exist on disk. */
  keptOnDisk: string[];
}

export type SkipReason = 'empty' | 'invalid' | 'failed';

export interface SkippedFile {
  path: string;
  reason: SkipReason | 'emptyFolder' | 'sourceUnreachable';
}

export interface ImportResultDto {
  imported: ModelFile[];
  duplicateCount: number;
  pendingArchives?: string[];
  skipped?: SkippedFile[];
}

export type ArchiveStatus = 'ok' | 'noModels' | 'tooLarge' | 'encrypted' | 'unreadable' | 'unsupported' | 'memoryLimit';

export interface ArchiveInfo {
  path: string;
  suggestedFolderName: string;
  modelCount: number;
  entryCount: number;
  unpackedSize: number;
  fileSize: number;
  modifiedUnixMs: number;
  status: ArchiveStatus;
}

export type ConflictMode = 'new' | 'merge';

export interface ArchiveRequest {
  path: string;
  folderName: string;
  onConflict: ConflictMode;
  expectedSize: number;
  expectedModifiedUnixMs: number;
}

export interface ArchiveOutcome {
  path: string;
  extractedTo: string | null;
  strippedRoot: string | null;
  existingSkipped: number;
  unsafeSkipped: number;
  blockedSkipped: number;
  /** Non-model files (TXT, PDF, ...) that were extracted but not added to the catalog. */
  otherFilesExtracted: number;
  /** Pictures, PDFs and text files that were moved into the companion folder of their model. */
  companionsAssigned: number;
  /** Extracted files of a type that is not allowed as a companion; they stay in the folder. */
  companionsIgnored: number;
  archiveDeleted: boolean;
  deleteError: string | null;
  error: string | null;
  /** Only set when `error` came from a frontend-side catch (see useFileImport); offers "Report problem". */
  unexpected?: boolean;
}

export interface ArchiveImportResult {
  imported: ModelFile[];
  duplicateCount: number;
  archives: ArchiveOutcome[];
  skipped?: SkippedFile[];
}

export interface ArchiveProgress {
  path: string;
  state: 'extracting' | 'importing' | 'done' | 'failed';
}

export interface TagCount {
  label: string;
  count: number;
  colorHue: number;
}

export type ViewMode = 'grid' | 'groupedGrid' | 'groupedList';
export type SortKey = 'name' | 'imported' | 'modified' | 'size' | 'vol' | 'viewed' | 'printStatus';

// Entry of the slicer registry in the backend; `id` is the database id.
export interface SlicerConfig {
  id: string;
  name: string;
  path: string;
}

/** Kind of an inventory entry. For 'resin', originalWeightG/remainingWeightG are milliliters. */
export type SpoolKind = 'filament' | 'resin';

export interface FilamentSpool {
  nozzleTempMin: number | null;
  nozzleTempMax: number | null;
  bedTempMin: number | null;
  bedTempMax: number | null;
  /** Recommended print speed in mm/s; null when not set. */
  printSpeedMin: number | null;
  printSpeedMax: number | null;

  id: string;
  material: string;
  manufacturer: string | null;
  color: string | null;
  location: string | null;
  diameterMm: number;
  originalWeightG: number;
  remainingWeightG: number;
  price: number | null;
  imagePng: string | null;
  /** Web lists omit image bytes and expose only this flag. */
  hasImage?: boolean;
  /** Color value `#rrggbb`; `color` stays the color name. */
  colorHex: string | null;
  /** Up to four colors of a multi-color spool (`#rrggbb`); empty = single-color. `colorHex` is always the first entry. */
  colorHexes: string[];
  /** Home location while the spool sits in a slot (then `location` is empty). */
  homeLocation: string | null;
  unitId: string | null;
  slotIndex: number | null;
  kind: SpoolKind;
}

export type UnitKind =
  | 'bambu_ams'
  | 'bambu_ams_lite'
  | 'bambu_ams_2_pro'
  | 'bambu_ams_ht'
  | 'bambu_ams_3h'
  | 'bambu_ams_3p'
  | 'creality_cfs'
  | 'prusa_mmu3'
  | 'anycubic_ace'
  | 'external'
  | 'custom'
  /** Resin vat of a resin printer: 1 place, fixed, resin only. */
  | 'resin_vat';

/** Printer kind, chosen on creation and fixed afterwards. */
export type PrinterKind = 'filament' | 'resin';

export interface MaterialUnit {
  id: string;
  printerId: string;
  name: string;
  kind: UnitKind;
  slotCount: number;
  bambuAmsIndex: number | null;
}

/** A zone of the print bed that parts must not cover (outline points in mm, bed origin). */
export interface PrinterKeepOut {
  id?: string;
  name: string | null;
  outline: [number, number][];
}

/** Nozzle material of a printer; `unknown` (also when missing) never triggers the abrasive-filament hint. */
export type NozzleMaterial = 'unknown' | 'brass' | 'hardened_steel' | 'tungsten_carbide' | 'ruby';

export interface PrinterDetails {
  /** `circle`: width and depth are the same diameter. Missing means rectangular. */
  bedShape?: 'rect' | 'circle';
  keepOuts?: PrinterKeepOut[];
  manufacturer: string | null;
  model: string | null;
  nozzleMm: number | null;
  nozzleMaterial?: NozzleMaterial;
  bedXMm: number | null;
  bedYMm: number | null;
  bedZMm: number | null;
}

export type MainView = 'catalog' | 'filament' | 'printers' | 'trash' | 'downloads' | 'thingiverse' | 'splitter';

/** What the backend says about the Thingiverse area; never the key itself. */
export interface ThingiverseSettings {
  enabled: boolean;
  hasToken: boolean;
  /** Bullets plus the last four characters, or null without a key. */
  tokenMask: string | null;
  usageToday: number;
  dailyLimit: number;
}
export interface ThingSummary {
  id: number;
  name: string;
  /** Empty when Thingiverse named no author. */
  authorName: string;
  licenseName: string | null;
  likeCount: number | null;
  previewAvailable: boolean;
  /** Address of the thing's page on Thingiverse. */
  url: string;
}
export interface ThingDetail extends ThingSummary {
  /** Plain text, never HTML. */
  description: string;
  createdAt: string | null;
  tags: string[];
}
export interface ThingiverseSearch {
  items: ThingSummary[];
  hasMore: boolean;
  page: number;
}
export interface PrinterNavigation { printerId?: string; reviewJobs?: boolean }

export interface PrinterHistoryJob {
  id: string;
  fileName: string;
  outcome: 'completed' | 'partial';
  printDurationS: number;
  usedMm: number;
  grams: number | null;
  state: 'open' | 'confirmed' | 'ignored';
  /** End of the print in local Unix seconds. */
  endedAt: number;
  /** The status as the printer reported it. */
  rawStatus: string;
  failureReason: string | null;
  failureNote: string | null;
  /** Closed by the program (no usage, or older history); never deducted. */
  autoClosed: boolean;
}

export interface PrintStatRow {
  printerId: string;
  /** End of the print in local Unix seconds. */
  endedAt: number;
  outcome: 'completed' | 'partial';
  rawStatus: string;
  printDurationS: number;
  /** Only confirmed prints carry grams. */
  grams: number | null;
  usedMm: number;
  material: string | null;
  state: 'open' | 'confirmed' | 'ignored';
  autoClosed: boolean;
  failureReason: string | null;
}

export interface PrintStatistics {
  rows: PrintStatRow[];
  /** More rows exist than were returned. */
  truncated: boolean;
  /** Earliest start of a printer connection (local Unix seconds). */
  firstConnectedAt: number | null;
}

export interface Printer extends PrinterDetails {
  id: string;
  name: string;
  kind: PrinterKind;
  units: MaterialUnit[];
  /** Own photo as a data URL; missing or null when none was chosen. */
  image?: string | null;
}

export interface CatalogIssues {
  orphaned: ModelFile[];
  duplicateGroups: ModelFile[][];
  /** Web: the scan stopped at a limit, so the lists may be incomplete. */
  truncated?: boolean;
  /** Models the server could not check reliably; shown, never offered for removal. Not sent by every server version. */
  unclear?: { path: string; root?: number; reason: string }[];
  /** Web: folders verified gone as a whole (the chain up to them is made of real directories) with the ids of their listed missing models. Not sent by every server version. */
  missingFolders?: { relativePath: string; root: number; models: string[] }[];
  /** Web: display names of the roots (last path component), indexed like `unclear[].root`. Not sent by every server version. */
  roots?: string[];
}

export interface Collection {
  id: string;
  name: string;
  modelCount: number;
}

/** Variants of one model, or the parts of a multi-part model. */
export type BundleKind = 'variants' | 'parts';

/** One file of a bundle. A member in the trash stays a member until it is deleted for good. */
export interface BundleMember {
  fileId: string;
  /** Order inside the bundle; the member with the smallest position is the title model. */
  position: number;
  label: string | null;
  inTrash: boolean;
}

/** Mirrors `BundleDto`: members come ordered by position; the list holds bundles of two or more members only. */
export interface Bundle {
  id: string;
  name: string;
  kind: BundleKind;
  createdAt: string;
  members: BundleMember[];
}

export type FilamentCheckStatus = 'ok' | 'swap' | 'short' | 'unknown' | 'no_data';

export interface FilamentSlotRef {
  printer: string;
  unit: string;
  slotNumber: number;
}

export interface FilamentSpoolUse {
  spoolId: string;
  label: string;
  colorName: string | null;
  remainingG: number;
  originalG: number;
  slot: FilamentSlotRef | null;
  location: string | null;
}

export interface FilamentNeedCheck {
  filamentType: string;
  color: string | null;
  neededG: number;
  status: Exclude<FilamentCheckStatus, 'no_data'>;
  missingG: number;
  spools: FilamentSpoolUse[];
  possible: FilamentSpoolUse[];
}

export interface FilamentCheck {
  fileId: string;
  status: FilamentCheckStatus;
  needs: FilamentNeedCheck[];
}

/**
 * `'disabled'` only comes from `test_printer_connection` when the
 * "Printer connection" switch is off (then no request goes out).
 */
export type PrinterConnectionError =
  | 'name_resolution_failed'
  | 'container_local_name'
  | 'container_loopback'
  | 'unreachable'
  | 'timeout'
  | 'connection_refused'
  | 'connection_reset'
  | 'server_busy'
  | 'auth_required'
  | 'auth_rejected'
  | 'api_key_invalid'
  | 'bad_response'
  | 'too_many_open_jobs'
  | 'history_missing'
  | 'address_not_allowed'
  | 'disabled';

/** What the backend derives from the stored failures (`printer_link::status`). */
export type PrinterConnectionStatus = 'ok' | 'reconnecting' | 'offline' | 'error' | 'paused';

export interface PrinterConnection {
  printerId: string;
  kind: 'moonraker';
  address: string;
  baseUrl: string | null;
  remoteVersion: string | null;
  /** Unix seconds: deductions start from here. */
  connectedSince: number;
  lastSyncedAt: number | null;
  lastError: PrinterConnectionError | null;
  errorSince: number | null;
  paused: boolean;
  /** Printer clock minus local clock in seconds; 0 when within 5 minutes. */
  clockOffsetS: number;
  /** Failed attempts in a row. */
  failures?: number;
  /** Whether a key is stored. The key itself never reaches the interface. */
  hasApiKey?: boolean;
  /** Absent only for data that predates the field; the views then derive it from `lastError` and `paused`. */
  status?: PrinterConnectionStatus;
}

export interface PrinterTestResult {
  ok: boolean;
  error: PrinterConnectionError | null;
  connection: PrinterConnection | null;
}

export interface OlderHistoryResult {
  /** New rows of history. */
  added: number;
  /** An error code of the connection, or `no_connection` when it was removed meanwhile. */
  error: string | null;
}

interface SpoolPlan {
  deductions?: { spoolId: string; grams: number }[];
  missingG?: number;
}

export interface PrinterSlot extends JobPreview {
  material: string | null;
  color: string | null;
  suggestedSpoolId: string | null;
}

export interface PrinterJob extends SpoolPlan {
  slots?: PrinterSlot[];
  id: string;
  printerId: string;
  printerName: string;
  fileName: string;
  outcome: 'completed' | 'partial';
  rawStatus: string;
  endedAt: number;
  printDurationS: number;
  usedMm: number;
  partialPercent: number | null;
  material: string | null;
  hasThumbnail: boolean;
  suggestedSpoolId: string | null;
  grams: number | null;
  materialMismatch: boolean;
  modelMatch: { fileId: string; fileName: string; sure: boolean } | null;
}

export type JobDecision = {
  jobId: string;
  fileId: string | null;
} & ({ spoolId: string } | { slotSpoolIds: (string | null)[] });

export interface JobPreview extends SpoolPlan {
  grams: number;
  materialMismatch: boolean;
}

export interface ConfirmResult {
  confirmed: number;
  failed: number;
}

export type ImportSource = 'files' | 'folder' | 'folderContents' | 'dropped' | 'splitter' | 'slicerReport' | 'setupAdopt' | 'archive';
export type ImportState = 'queued' | 'scanning' | 'importing' | 'placing' | 'cancelling' | 'cancelled' | 'finished' | 'failed';
export interface ImportCounts {
  imported: number;
  importedNotPlaced: number;
  duplicate: number;
  skipped: number;
  archive: number;
  known: number;
}
export interface ImportArchiveModels {
  imported: ModelFile[];
  duplicates: { entryPath: string; kind: 'path' | 'hash' }[];
  skipped: { entryPath: string; reason: 'unsafe' | 'blocked' | 'existing' | 'empty' | 'invalid' | 'failed' }[];
}
export type ImportArchiveResult =
  | { path: string; state: 'pending'; grantId: string; cancelled?: boolean; noModels?: boolean }
  | (ArchiveOutcome & { state: 'finished' | 'failed'; models: ImportArchiveModels });
export interface ImportJobResult {
  jobId: string;
  source: ImportSource;
  state: 'finished' | 'cancelled' | 'failed';
  parentJobId: string | null;
  jobError: { kind: 'database' | 'unauthorized' | 'targetMissing' | 'internal'; message: string } | null;
  scanComplete: boolean;
  archivesSkipped: number;
  placementRequired: boolean;
  groups: {
    imported: { path: string; fileId: string; folderId: string | null; savedAs?: string }[];
    importedNotPlaced: { path: string; fileId: string; reason: 'sourceUnreachable' | 'unsafe' | 'storageFull' | 'storageOffline' | 'cancelled' | 'targetMissing' | 'moveFailed' | 'protected' | 'jobFailed' }[];
    duplicate: { path: string; kind: 'path' | 'hash'; existingFileId?: string | null; existingFileName?: string | null }[];
    skipped: { path: string; reason: SkipReason | 'unsupported' | 'notStarted' | 'sourceMissing' | 'sourceUnreachable' | 'storageFull' | 'unsafe' | 'emptyFolder' }[];
    archive: ImportArchiveResult[];
  };
  counts: ImportCounts;
}
export interface ImportProgress {
  source?: ImportSource;
  jobId: string;
  state: ImportState;
  scanComplete: boolean;
  archivesSkipped: number;
  total: number | null;
  found: number;
  done: number;
  inFlight: number;
  counts: ImportCounts;
  current: string | null;
  elapsedMs: number;
}
export interface StartedImport { jobId: string | null }

export type SortDirection = 'asc' | 'desc';

/** `other` is a CAD source or document: stored and handed back, never launched. */
export type CompanionKind = 'image' | 'pdf' | 'text' | 'other';

/** An extra file of a model (picture, PDF, text, other format). Trashed ones have `deletedAt` set. */
export interface Companion {
  id: string;
  fileId: string;
  name: string;
  path: string;
  kind: CompanionKind;
  sizeBytes: number | null;
  addedAt: string;
  deletedAt: string | null;
  /** The file is gone from disk. A state of this entry only, never a catalog change. */
  missing: boolean;
}

/** A companion as the web lists it: read only, no server path, trashed ones are never sent. */
export interface WebCompanion {
  id: string;
  fileId: string;
  name: string;
  kind: CompanionKind;
  sizeBytes: number | null;
  addedAt: string;
  /** Gone from disk or failing the server's safety checks: listed, not served. */
  missing: boolean;
  /** Whether to request an image or optional embedded CAD preview. */
  previewable: boolean;
  /** Set for a file that was removed on its own and waits in the trash (web build only). */
  deletedAt?: string;
  /** Only with `deletedAt`: false when the file sits in the desktop's trash and can only be restored there. */
  restorable?: boolean;
}

export interface CompanionOpenInfo {
  id: string;
  name: string;
  path: string;
  kind: CompanionKind;
}

/** A folder that is checked for new model files. */
export interface SourceFolder {
  id: string;
  path: string;
  addedAt: string;
  /** The folder exists and still is the folder that was added. */
  reachable: boolean;
  /** Web only: the configured server root and the path below it; null when the folder lies outside every root. */
  rootIdx?: number | null;
  rel?: string | null;
}

/** A source root the web server offers for browsing. */
export interface SourceDirRoot { rootIdx: number; name: string }

/** One child of a browsed server folder: a subfolder or a supported model file. */
export interface SourceDirEntry {
  /** Path below the root, `/`-separated. */
  rel: string;
  name: string;
  directory: boolean;
  /** Supported model files in the entry, subfolders included; a lower bound when `truncated`. */
  fileCount: number;
  truncated: boolean;
}

export interface SourceDirListing {
  roots: SourceDirRoot[];
  rootIdx?: number;
  rel?: string;
  entries: SourceDirEntry[];
  /** The server stopped looking at its entry limit. */
  truncated: boolean;
}

export interface SourceFile {
  path: string;
  /** Path below the source folder, with `/` separators. */
  relativePath: string;
  sizeBytes: number;
  /** Id of a catalog model with identical content, when it could be compared. */
  duplicateOfId: string | null;
}

/** New model files of one source folder. */
export interface SourceScan {
  folderId: string;
  folderPath: string;
  files: SourceFile[];
  /** Entries that could not be read and were left out. */
  skipped: number;
  /** The check stopped at its entry limit; there may be more files. */
  truncated: boolean;
  /** The folder could not be checked (missing, moved, or no longer allowed). */
  unreachable: boolean;
  /** The folder holds nothing at all: empty, or a mount point without its drive. */
  empty?: boolean;
}

/** A catalog row whose path lies outside the folders the web server serves. Never a usable path. */
export interface BackupPathWarning {
  table: string;
  column: string;
  row_id: number;
  /** Shortened file name for display only. */
  display_path: string;
}

/** What the server found in an uploaded catalog backup (field names as the server sends them). */
export interface BackupRestoreReport {
  schema_version: number;
  migration_needed: boolean;
  model_count: number;
  folder_count: number;
  collection_count: number;
  source_folder_count: number;
  path_warnings: BackupPathWarning[];
  unreachable_source_folders: string[];
}

/** A checked backup waiting on the server. The token is the only handle to it. */
export interface BackupPreview {
  token: string;
  report: BackupRestoreReport;
  settingsIgnored: boolean;
}
