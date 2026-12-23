import type { ModelFile, ModelFileSummary } from '../types';

// Embeds a slim `ModelFileSummary` into the full `ModelFile` shape so
// all components see the same type. Fields not delivered
// (customImage, sliceInfo, printInfo, costEstimate, sourceUrl) get
// neutral defaults and are only loaded later via `ensureFullModel()`.
export function summaryToModelFile(s: ModelFileSummary): ModelFile {
  return {
    id: s.id,
    name: s.name,
    path: s.path,
    fileType: s.fileType,
    printDataState: s.printDataState,
    printFacts: s.printFacts,
    folderId: s.folderId,
    tags: [],
    origin: 'local',
    sync: 'local-only',
    dimensionsMm: s.dimensionsMm,
    plateDimensions: s.plateDimensions,
    volumeCm3: s.volumeCm3,
    objectCount: s.objectCount,
    plateCount: s.plateCount ?? null,
    materials: s.materials,
    fileSizeBytes: s.fileSizeBytes,
    importedAt: s.importedAt,
    fileModifiedAt: s.fileModifiedAt,
    printStatus: s.printStatus,
    estimatedWeightG: s.estimatedWeightG,
    weightSource: s.weightSource,
    sliceInfo: null,
    printInfo: null,
    costEstimate: null,
    lastViewedAt: s.lastViewedAt,
    contentHash: s.contentHash,
    creator: s.creator,
    customImage: null,
    thumbnailImage: null,
    renderSnapshotImage: null,
    hasThumbnail: s.hasThumbnail,
    hasRenderSnapshot: s.hasRenderSnapshot,
    sourceUrl: null,
    license: s.license,
    sourcePlatform: s.sourcePlatform,
    sourceModelId: s.sourceModelId,
    sourceProfileId: s.sourceProfileId,
    queuePosition: s.queuePosition,
    favorite: s.favorite,
    deletedAt: null,
    summaryOnly: true,
  };
}
