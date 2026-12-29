//! Registry of the error codes the backend sends to the interface instead of
//! German prose. The frontend owns every wording (`src/i18n`, four languages);
//! the backend only names what went wrong and passes plain data (names, paths,
//! numbers) as `params`.
//!
//! The list is the single source: `CmdError::coded` accepts nothing else, and
//! `src/lib/errorCodes.json` mirrors it so a frontend test can check each code
//! against all four dictionaries. It lives in the core so the web server and the
//! desktop adapter name the same codes.

/// Codes that predate the registry and are sent as a bare `message` string. They
/// stay as they are; listing them here lets the shared list and the tests cover
/// them too.
pub const LEGACY_CODES: &[&str] = &[
    "cancelled",
    "container",
    "containerExternalUnavailable",
    "containerSlicerUnavailable",
    "containerFileManagerUnavailable",
    "companionOpenContainer",
    "linuxMenuForeignFile",
    "linuxMenuThirdParty",
    "imageUploadTooLarge",
    "imageUploadUnsupported",
    "imageUploadUnreadable",
    "importActive",
];

macro_rules! error_codes {
    ($($(#[$doc:meta])* $variant:ident => $name:literal,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum ErrorCode { $($(#[$doc])* $variant,)* }

        impl ErrorCode {
            /// Every registered code, in declaration order.
            pub const ALL: &'static [ErrorCode] = &[$(ErrorCode::$variant,)*];

            /// The camelCase text that travels as `CmdError::message`.
            pub const fn as_str(self) -> &'static str {
                match self { $(ErrorCode::$variant => $name,)* }
            }
        }
    };
}

error_codes! {
    PrinterAddressNotAllowed => "printerAddressNotAllowed",
    UiSettingsInvalid => "uiSettingsInvalid",
    UiSettingsUnavailable => "uiSettingsUnavailable",
    // Folder names. The wording differs per kind, so each kind has full codes of its
    // own; only the offending character is a parameter.
    FolderNameEmpty => "folderNameEmpty",
    /// params: the character, or `U+XXXX` for a control character.
    FolderNameForbiddenChar => "folderNameForbiddenChar",
    FolderNameTooLong => "folderNameTooLong",
    FolderNameNotAllowed => "folderNameNotAllowed",
    FolderNameEndsWithDotOrSpace => "folderNameEndsWithDotOrSpace",
    FolderNameWindowsReserved => "folderNameWindowsReserved",
    // File names.
    FileNameEmpty => "fileNameEmpty",
    /// params: the character, or `U+XXXX` for a control character.
    FileNameForbiddenChar => "fileNameForbiddenChar",
    FileNameTooLong => "fileNameTooLong",
    FileNameNotAllowed => "fileNameNotAllowed",
    FileNameEndsWithDotOrSpace => "fileNameEndsWithDotOrSpace",
    FileNameWindowsReserved => "fileNameWindowsReserved",
    // Creating, renaming and moving folders.
    /// params: path of the existing folder.
    FolderExists => "folderExists",
    CatalogRootProtected => "catalogRootProtected",
    /// params: path of the existing target.
    RenameTargetFolderExists => "renameTargetFolderExists",
    FolderMoveIntoSelf => "folderMoveIntoSelf",
    FolderMoveIntoDescendant => "folderMoveIntoDescendant",
    FolderMoveIntoSelfOrDescendant => "folderMoveIntoSelfOrDescendant",
    /// params: path of the folder.
    FolderMissingOnDisk => "folderMissingOnDisk",
    /// params: path of the target folder.
    TargetFolderMissingOnDisk => "targetFolderMissingOnDisk",
    FolderMoveAlreadyThere => "folderMoveAlreadyThere",
    /// params: path that is taken.
    FolderMoveNameTaken => "folderMoveNameTaken",
    // Setting up the catalog folder.
    CatalogDirNoPermission => "catalogDirNoPermission",
    CatalogDirNameTooLong => "catalogDirNameTooLong",
    CatalogDirNameInvalid => "catalogDirNameInvalid",
    CatalogDirRaced => "catalogDirRaced",
    CatalogDirIsFile => "catalogDirIsFile",
    CatalogDirIsLink => "catalogDirIsLink",
    // Deleting a folder (app trash) and removing it from the catalog.
    FolderNotFound => "folderNotFound",
    CatalogRootNotDeletable => "catalogRootNotDeletable",
    InvalidCatalogId => "invalidCatalogId",
    ModelNotFoundOrTrashed => "modelNotFoundOrTrashed",
    CatalogBaseDirProtected => "catalogBaseDirProtected",
    // Moving and renaming files.
    FileInTrash => "fileInTrash",
    /// params: path of the file.
    FileMissingOnDisk => "fileMissingOnDisk",
    /// The model's file is no longer in the trash folder (restoring it alone is impossible).
    TrashFileMissing => "trashFileMissing",
    /// params: number of files, limit.
    MoveTooManyFiles => "moveTooManyFiles",
    /// params: path of the existing target.
    FileTargetExists => "fileTargetExists",
    /// The file was copied to its new place but the old one could not be removed, so both exist.
    /// params: path of the old file, path of the new file.
    MoveIncomplete => "moveIncomplete",
    // Companion files that travel with a model.
    ModelPathInvalid => "modelPathInvalid",
    CompanionFolderUnverifiable => "companionFolderUnverifiable",
    CompanionFolderNotReal => "companionFolderNotReal",
    CompanionFolderElsewhere => "companionFolderElsewhere",
    CompanionTargetFolderBlocked => "companionTargetFolderBlocked",
    /// params: the reason reported by the operating system.
    CompanionTargetFolderCreateFailed => "companionTargetFolderCreateFailed",
    /// params: file name of the companion.
    CompanionNameTaken => "companionNameTaken",
    // Source folders.
    SourceFolderMissing => "sourceFolderMissing",
    SourceNotAFolder => "sourceNotAFolder",
    SourceFolderUnreadable => "sourceFolderUnreadable",
    SourceFolderMoved => "sourceFolderMoved",
    SourceRootNotAllowed => "sourceRootNotAllowed",
    SourcePathInvalid => "sourcePathInvalid",
    SourceFolderProtected => "sourceFolderProtected",
    SourceFolderInCatalog => "sourceFolderInCatalog",
    SourceFolderDuplicate => "sourceFolderDuplicate",
    SourceFolderOverlap => "sourceFolderOverlap",
    SourceFolderNotFound => "sourceFolderNotFound",
    SourceFileNotNew => "sourceFileNotNew",
    FolderNotPicked => "folderNotPicked",
    SourceNoCatalogFolder => "sourceNoCatalogFolder",
    SourceImportSpace => "sourceImportSpace",
    SourceImportLimit => "sourceImportLimit",
    SourceNoFilesSelected => "sourceNoFilesSelected",
    // Restored rows still wait for their local content hash; imports would miss duplicates.
    CatalogHashCheckPending => "catalogHashCheckPending",
    // Restoring a catalog backup.
    CatalogInUse => "catalogInUse",
    BackupNotZip => "backupNotZip",
    /// params: name of the missing entry.
    BackupMissingEntry => "backupMissingEntry",
    /// params: entry name, size in MB (rounded up), limit in MB.
    BackupEntryTooLarge => "backupEntryTooLarge",
    BackupSettingsNotUtf8 => "backupSettingsNotUtf8",
    BackupInvalidDatabase => "backupInvalidDatabase",
    BackupNetworkFolderUnknown => "backupNetworkFolderUnknown",
    // Web server: session, host checks and request shape. Every wording lives in the
    // interface; a server fault always uses `webServerInternal` and never carries text
    // from the database or the operating system.
    WebLoginRequired => "webLoginRequired",
    WebSessionExpired => "webSessionExpired",
    WebPasswordIncorrect => "webPasswordIncorrect",
    WebCurrentPasswordIncorrect => "webCurrentPasswordIncorrect",
    /// params: lowest and highest number of characters.
    WebPasswordLength => "webPasswordLength",
    WebPasswordUnchanged => "webPasswordUnchanged",
    WebPasswordGuessable => "webPasswordGuessable",
    WebPasswordChangeRequired => "webPasswordChangeRequired",
    WebPasswordChangeActive => "webPasswordChangeActive",
    WebPasswordCheckBusy => "webPasswordCheckBusy",
    WebTooManyAttempts => "webTooManyAttempts",
    WebTooManyRequests => "webTooManyRequests",
    WebCsrfInvalid => "webCsrfInvalid",
    WebHostNotAllowed => "webHostNotAllowed",
    WebHostHeaderInvalid => "webHostHeaderInvalid",
    WebOriginNotAllowed => "webOriginNotAllowed",
    WebProxyHeaderInvalid => "webProxyHeaderInvalid",
    WebMethodNotAllowed => "webMethodNotAllowed",
    WebNotFound => "webNotFound",
    WebRequestTimeout => "webRequestTimeout",
    WebBodyTooLarge => "webBodyTooLarge",
    WebCommandUnavailable => "webCommandUnavailable",
    /// The write path is busy; the client retries once on its own.
    WebWriteBusy => "webWriteBusy",
    RestoreBackupInvalid => "restoreBackupInvalid",
    RestoreFailed => "restoreFailed",
    RestoreDrainTimeout => "restoreDrainTimeout",
    RestoreJournalPending => "restoreJournalPending",
    RestoreUploadsPending => "restoreUploadsPending",
    RestoreRecoveryFailed => "restoreRecoveryFailed",
    Maintenance => "maintenance",
    WebServerInternal => "webServerInternal",
    // Web server: arguments of a request.
    ReqInvalidArguments => "reqInvalidArguments",
    ReqInvalidIds => "reqInvalidIds",
    /// params: the highest number of IDs allowed.
    ReqIdsTooMany => "reqIdsTooMany",
    PrinterDetailUnknown => "printerDetailUnknown",
    // Downloads and slicer links.
    FileNotFound => "fileNotFound",
    DlPathNotAllowed => "dlPathNotAllowed",
    DlRangeInvalid => "dlRangeInvalid",
    DlTooManyDownloads => "dlTooManyDownloads",
    SlicerLinkExpired => "slicerLinkExpired",
    // Tags, printers and spools (database and write path).
    TagNameUnchanged => "tagNameUnchanged",
    TagNameExists => "tagNameExists",
    TagNameEmpty => "tagNameEmpty",
    TagNameInvalid => "tagNameInvalid",
    /// params: the highest number of characters.
    TagNameTooLong => "tagNameTooLong",
    /// params: the highest number of blocked tags.
    BlockedTagsLimit => "blockedTagsLimit",
    /// The "what do you print with" choice was none of filament, resin or both.
    PrintTechnologyInvalid => "printTechnologyInvalid",
    /// The slicer report is gone (already handled elsewhere, or removed).
    SlicerReportNotFound => "slicerReportNotFound",
    /// The chosen model is not an active model of the catalog (G-code and resin entries do not count).
    SlicerReportModelInvalid => "slicerReportModelInvalid",
    /// The decision was neither link nor dismiss.
    SlicerReportActionInvalid => "slicerReportActionInvalid",
    PrinterNameEmpty => "printerNameEmpty",
    /// params: the highest number of characters.
    PrinterNameTooLong => "printerNameTooLong",
    PrinterOrderIncomplete => "printerOrderIncomplete",
    PrinterNotFound => "printerNotFound",
    PrinterJobNotFound => "printerJobNotFound",
    /// A reason for ending early can only be set on a print that ended early.
    PrinterJobNotPartial => "printerJobNotPartial",
    PrintFailureReasonUnknown => "printFailureReasonUnknown",
    /// params: the highest number of characters.
    PrinterManufacturerTooLong => "printerManufacturerTooLong",
    /// params: the highest number of characters.
    PrinterModelTooLong => "printerModelTooLong",
    /// params: lowest and highest value in mm.
    PrinterNozzleOutOfRange => "printerNozzleOutOfRange",
    /// params: axis (X, Y or Z), lowest and highest value in mm.
    PrinterBedOutOfRange => "printerBedOutOfRange",
    PrinterBedShapeInvalid => "printerBedShapeInvalid",
    PrinterNozzleMaterialInvalid => "printerNozzleMaterialInvalid",
    PrinterCircleDimensionsInvalid => "printerCircleDimensionsInvalid",
    PrinterKeepOutLimit => "printerKeepOutLimit",
    PrinterKeepOutPointCount => "printerKeepOutPointCount",
    PrinterKeepOutNonFinite => "printerKeepOutNonFinite",
    PrinterKeepOutOutsideBed => "printerKeepOutOutsideBed",
    PrinterKeepOutNotSimple => "printerKeepOutNotSimple",
    SpoolTemplateNotFound => "spoolTemplateNotFound",
    BottleNotFound => "bottleNotFound",
    /// params: lowest and highest count.
    RestockCountOutOfRange => "restockCountOutOfRange",
    InvalidCount => "invalidCount",
    InvalidAmount => "invalidAmount",
    AmountNotPositive => "amountNotPositive",
    ConsumeNotPositive => "consumeNotPositive",
    SpoolGroupTemperaturesFailed => "spoolGroupTemperaturesFailed",
    InvalidPrintTemperature => "invalidPrintTemperature",
    InvalidPrintSpeed => "invalidPrintSpeed",
    InvalidPrice => "invalidPrice",
    /// params: the highest number of colors.
    SpoolColorsTooMany => "spoolColorsTooMany",
    InvalidColor => "invalidColor",
    InvalidMaterialKind => "invalidMaterialKind",
    MaterialEmpty => "materialEmpty",
    InvalidDiameter => "invalidDiameter",
    ConsumeOnlyResin => "consumeOnlyResin",
    InvalidSlot => "invalidSlot",
    /// params: the highest number of entries.
    WebLimitReached => "webLimitReached",
    /// params: the highest total size of all spool images, in megabytes.
    WebImageQuotaReached => "webImageQuotaReached",
    // Catalog entries written from the web.
    EntryNotFound => "entryNotFound",
    TextEmpty => "textEmpty",
    /// params: the highest number of characters.
    TextTooLong => "textTooLong",
    InvalidPrintStatus => "invalidPrintStatus",
    PositionTooLarge => "positionTooLarge",
    InvalidSourceUrl => "invalidSourceUrl",
    /// params: the highest number of characters.
    LicenseInvalid => "licenseInvalid",
    InvalidPrintTime => "invalidPrintTime",
    InvalidPhoto => "invalidPhoto",
    NotAListMember => "notAListMember",
    // Reading and importing files.
    /// params: the limit in bytes.
    FileTooLarge => "fileTooLarge",
    PreviewTooLarge => "previewTooLarge",
    /// The file holds no mesh to show (for example a sliced package with G-code only).
    GeometryEmpty => "geometryEmpty",
    /// params: the file extension.
    FileFormatUnsupported => "fileFormatUnsupported",
    SpoolNotFound => "spoolNotFound",
    ImportFixedFolderNeedsFiles => "importFixedFolderNeedsFiles",
    // Web server: reads and rescans.
    WebServerBusy => "webServerBusy",
    GeometryUnavailable => "geometryUnavailable",
    RescanRunning => "rescanRunning",
    RescanUnavailable => "rescanUnavailable",
    RescanTimeout => "rescanTimeout",
    CompanionTooLarge => "companionTooLarge",
    CompanionNotFound => "companionNotFound",
    // Saving a model as STL.
    StlSourceIsStl => "stlSourceIsStl",
    StlTargetIsSource => "stlTargetIsSource",
    /// params: file name of the existing target.
    StlTargetExists => "stlTargetExists",
    StlNothingToExport => "stlNothingToExport",
    /// params: number of triangles, limit.
    StlTooLarge => "stlTooLarge",
    StlSourceChanged => "stlSourceChanged",
    StlSourceUnreadable => "stlSourceUnreadable",
    StlSourceTooLarge => "stlSourceTooLarge",
    StlStepUnavailable => "stlStepUnavailable",
    /// params: the reason reported by the operating system.
    StlWriteFailed => "stlWriteFailed",
    // Files the operating system opened with the app.
    OpenSourceUnknown => "openSourceUnknown",
    // Dragging catalog files out of the window (prototype, off by default).
    DragDisabled => "dragDisabled",
    DragFileMissing => "dragFileMissing",
    DragNotSliceable => "dragNotSliceable",
    /// params: the reason reported by the system.
    DragFailed => "dragFailed",
    // Thingiverse search with the user's own key. The key, the address and the search
    // term never appear in a code or its params.
    ThingiverseDisabled => "thingiverseDisabled",
    ThingiverseNoToken => "thingiverseNoToken",
    ThingiverseTokenFormat => "thingiverseTokenFormat",
    ThingiverseTokenInvalid => "thingiverseTokenInvalid",
    /// The protection service in front of Thingiverse answered instead of the API.
    ThingiverseBlocked => "thingiverseBlocked",
    /// params: seconds to wait.
    ThingiverseRateLimited => "thingiverseRateLimited",
    ThingiverseDailyLimit => "thingiverseDailyLimit",
    ThingiverseOffline => "thingiverseOffline",
    ThingiverseTimeout => "thingiverseTimeout",
    ThingiverseBadResponse => "thingiverseBadResponse",
    ThingiverseNotFound => "thingiverseNotFound",
    ThingiverseQueryInvalid => "thingiverseQueryInvalid",
    // Bundles of files.
    BundleNotFound => "bundleNotFound",
    /// params: the lowest number of files.
    BundleTooFewFiles => "bundleTooFewFiles",
    /// params: the highest number of files.
    BundleTooManyFiles => "bundleTooManyFiles",
    BundleDuplicateFiles => "bundleDuplicateFiles",
    BundleKindInvalid => "bundleKindInvalid",
    /// params: the highest number of characters.
    BundleNameInvalid => "bundleNameInvalid",
    /// params: the highest number of characters.
    BundleLabelInvalid => "bundleLabelInvalid",
    // Slicers, archives, updates and other desktop actions.
    SlicerExeNotFound => "slicerExeNotFound",
    SlicerPathNotFile => "slicerPathNotFile",
    SlicerPathNotExecutable => "slicerPathNotExecutable",
    SlicerPathNotExe => "slicerPathNotExe",
    ModelFileNotFound => "modelFileNotFound",
    /// Opening several files in the slicer: the list is empty.
    SlicerOpenEmpty => "slicerOpenEmpty",
    /// Opening several files in the slicer: a file is listed twice.
    SlicerOpenDuplicate => "slicerOpenDuplicate",
    /// Opening several files in the slicer: too many files. params: the highest number.
    SlicerOpenTooMany => "slicerOpenTooMany",
    BackupEntryNameInvalid => "backupEntryNameInvalid",
    BackupEntryNameUnsafeOnWindows => "backupEntryNameUnsafeOnWindows",
    UpdateNoLongerAvailable => "updateNoLongerAvailable",
    UpdateTestBuild => "updateTestBuild",
    UpdateNotDownloaded => "updateNotDownloaded",
    // Add-on packages (the model splitter).
    AddonUnavailable => "addonUnavailable",
    AddonBusy => "addonBusy",
    AddonNotPublished => "addonNotPublished",
    /// params: the HTTP status, or empty when the connection itself failed.
    AddonDownloadFailed => "addonDownloadFailed",
    AddonManifestInvalid => "addonManifestInvalid",
    /// params: the version found, the version expected.
    AddonVersionMismatch => "addonVersionMismatch",
    AddonTooLarge => "addonTooLarge",
    AddonCorrupt => "addonCorrupt",
    AddonSignatureInvalid => "addonSignatureInvalid",
    AddonDiskFull => "addonDiskFull",
    /// params: the OS error kind.
    AddonWriteFailed => "addonWriteFailed",
    AddonNotInstalled => "addonNotInstalled",
    /// params: short code of what went wrong (for example `timeout`, `crashed`).
    AddonEngineFailed => "addonEngineFailed",
    // Optional manufacturer picture packs.
    ImagePackUnavailable => "imagePackUnavailable",
    ImagePackBusy => "imagePackBusy",
    ImagePackNotPublished => "imagePackNotPublished",
    /// params: the HTTP status, or empty when the connection itself failed.
    ImagePackDownloadFailed => "imagePackDownloadFailed",
    ImagePackManifestInvalid => "imagePackManifestInvalid",
    ImagePackTooLarge => "imagePackTooLarge",
    ImagePackCorrupt => "imagePackCorrupt",
    ImagePackSignatureInvalid => "imagePackSignatureInvalid",
    ImagePackDiskFull => "imagePackDiskFull",
    ImagePackWriteFailed => "imagePackWriteFailed",
    ImagePackNotInstalled => "imagePackNotInstalled",
    // The model splitter's own actions.
    /// params: the translation key of the engine's error (`splitterErr...`).
    SplitterFailed => "splitterFailed",
    SplitterBusy => "splitterBusy",
    SplitterSessionGone => "splitterSessionGone",
    /// Every kept result is still in use (a save, a running job, an open proposal); nothing is
    /// deleted, the user finishes or closes one first.
    SplitterSessionsPinned => "splitterSessionsPinned",
    /// The catalog was reset or restored from a backup after the result was made: its model may
    /// be another one now, so it is neither saved nor exported nor used as input.
    SplitterCatalogChanged => "splitterCatalogChanged",
    SplitterSourceUnreadable => "splitterSourceUnreadable",
    /// params: the OS error kind.
    SplitterWriteFailed => "splitterWriteFailed",
    SplitterTargetTaken => "splitterTargetTaken",
    /// params: name of the file that already exists.
    SplitterTargetExists => "splitterTargetExists",
    /// The save would write onto the model that was split (also through a link).
    SplitterTargetIsSource => "splitterTargetIsSource",
    /// The engine was ended while it worked, most likely for lack of memory.
    SplitterOutOfMemory => "splitterOutOfMemory",
    // AI access (MCP) to the splitter.
    /// The local channel for AI access could not be opened (folder not private, no randomness).
    SplitterAiStartFailed => "splitterAiStartFailed",
    /// The proposal is gone: withdrawn, already decided, or its connection ended.
    SplitterAiProposalGone => "splitterAiProposalGone",
    /// The model, printer or cut the proposal was checked against changed since then.
    SplitterAiInputChanged => "splitterAiInputChanged",
    /// What the window showed of an AI proposal (resolved printer, steps, cut) is no longer what
    /// would run; the proposal waits to be looked at and approved again.
    SplitterAiReviewChanged => "splitterAiReviewChanged",
    ArchiveTargetNotApproved => "archiveTargetNotApproved",
    /// params: path of the target folder.
    ArchiveTargetMissing => "archiveTargetMissing",
    ArchiveTypeUnknown => "archiveTypeUnknown",
    OnlyWebAddresses => "onlyWebAddresses",
    /// No default browser, or the system could not start it.
    BrowserOpenFailed => "browserOpenFailed",
    LogPreviewExpired => "logPreviewExpired",
    /// params: what went wrong while writing the backup.
    RemovalBackupFailed => "removalBackupFailed",
    /// The catalog database is larger than the restore accepts, so no usable backup can be made.
    RemovalBackupTooLarge => "removalBackupTooLarge",
    // Startup notice after an update.
    UpdateBackupFolderMissing => "updateBackupFolderMissing",
    // Reading sliced G-code files. The file name never appears in a code or its params.
    GcodeFileUnreadable => "gcodeFileUnreadable",
    BgcodeNotBgcode => "bgcodeNotBgcode",
    BgcodeVersionUnsupported => "bgcodeVersionUnsupported",
    BgcodeCorrupt => "bgcodeCorrupt",
    BgcodeChecksum => "bgcodeChecksum",
    BgcodeCompressionUnsupported => "bgcodeCompressionUnsupported",
    BgcodeTooLarge => "bgcodeTooLarge",
    SourceFolderDisconnected => "sourceFolderDisconnected",
    SourceImportWriteFailed => "sourceImportWriteFailed",
    StorageOffline => "storageOffline",
    StorageFull => "storageFull",
    StorageTimeout => "storageTimeout",
    CatalogRootNotMounted => "catalogRootNotMounted",
    StorageBusy => "storageBusy",
    SourceFolderEmpty => "sourceFolderEmpty",
}

#[cfg(test)]
#[path = "error_code_tests.rs"]
mod tests;
