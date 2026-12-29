import { NativeDragState } from '../lib/nativeDrag';
import { useCallback, useEffect, useRef, useState } from 'react';
import { getCurrentWebview } from '../lib/webview';
import * as api from '../lib/api/importExport';
import { importSourceFiles } from '../lib/api/sourceFolders';
import { addExternalToCatalog } from '../lib/api/openRequests';
import { countsWithArchiveModels } from '../lib/importCounts';
import { toAppError } from '../lib/errors';
import type { DropTarget } from '../lib/externalDrop';
import type { ArchiveInfo, ArchiveRequest, ImportJobResult, ImportProgress, ImportResultDto, ImportSource, SkippedFile, StartedImport } from '../types';

interface UseFileImportArgs {
  enabled: boolean;
  catalogBaseDir: string | null;
  activeFolderId: string;
  targetName?: string;
  rootFolderId?: string;
  /** Folder under the drop position; without it a drop is catalogued in place. */
  resolveDropTarget?: (position: { x: number; y: number }) => DropTarget;
  /** A drop on a folder that is no target: nothing is imported. */
  onDropRejected?: (target: Extract<DropTarget, { kind: 'invalid' }>) => void;
  onImported: (result: ImportResultDto) => void;
  /** Ids of files an import has just added, for follow-up hints; the file list may not hold them yet. */
  onAdded?: (fileIds: string[]) => void;
  refreshFolders: () => void;
  refreshFiles: () => void;
  refreshTags: () => void;
}
export interface ImportJobMeta { jobId: string; source: ImportSource; targetName?: string }
const storageKey = 'catalog-import-jobs';
const terminal = (state: string) => ['finished', 'cancelled', 'failed'].includes(state);
const emptyCounts = { imported: 0, importedNotPlaced: 0, duplicate: 0, skipped: 0, archive: 0, known: 0 };
const initialProgress = (jobId: string): ImportProgress => ({ jobId, state: 'queued', scanComplete: false, archivesSkipped: 0, total: null, found: 0, done: 0, inFlight: 0, counts: emptyCounts, current: null, elapsedMs: 0 });

export function useFileImport(args: UseFileImportArgs) {
  const latest = useRef(args); latest.current = args;
  const jobs = useRef(new Map<string, { meta: ImportJobMeta; progress: ImportProgress }>());
  const lastMeta = useRef<ImportJobMeta | null>(null);
  const completed = useRef(new Set<string>());
  const parents = useRef(new Map<string, string>());
  const mounted = useRef(true);
  const [, update] = useState(0);
  const [result, setResult] = useState<ImportJobResult | null>(null);
  const [lastJob, setLastJob] = useState<{ meta: ImportJobMeta; progress: ImportProgress } | null>(null);
  const [error, setError] = useState<ReturnType<typeof toAppError> | null>(null);
  const [unreachableSources, setUnreachableSources] = useState<string[]>([]);
  const [emptySources, setEmptySources] = useState<string[]>([]);
  const [pendingArchives, setPendingArchives] = useState<ArchiveInfo[] | null>(null);
  // Folder a drop landed on: the archive dialog of that drop suggests it as extraction folder.
  const [archiveDropTarget, setArchiveDropTarget] = useState<string | null>(null);
  // Setup still uses the legacy DTO and its summary.
  const [importBanner, setImportBanner] = useState<{ imported: number; duplicates: number; skipped: SkippedFile[]; otherFilesExtracted?: number; companionsAssigned?: number; companionsIgnored?: number; jobHasProblems?: boolean } | null>(null);
  const mergeImported = useCallback((value: ImportResultDto) => {
    latest.current.onImported(value);
    latest.current.onAdded?.(value.imported.map(file => file.id));
    if (value.duplicateCount || value.skipped?.length) setImportBanner({ imported: value.imported.length, duplicates: value.duplicateCount, skipped: value.skipped ?? [] });
  }, []);
  const persist = useCallback(() => {
    const remembered = [...jobs.current.values()].map(j => j.meta);
    if (lastMeta.current && !jobs.current.has(lastMeta.current.jobId)) remembered.push(lastMeta.current);
    try { sessionStorage.setItem(storageKey, JSON.stringify(remembered)); } catch { /* Storage may be unavailable. Events still work. */ }
    if (mounted.current) update(v => v + 1);
  }, []);
  const reportTarget = useRef<string | undefined>(undefined);
  const receiveProgress = useCallback((progress: ImportProgress) => {
    if (!mounted.current) return;
    if (completed.current.has(progress.jobId)) return;
    const previous = jobs.current.get(progress.jobId);
    const meta: ImportJobMeta = previous?.meta ?? {
      jobId: progress.jobId, source: progress.source ?? 'files',
      ...(progress.source === 'slicerReport' ? { targetName: reportTarget.current } : {}),
    };
    jobs.current.set(progress.jobId, { meta, progress });
    persist();
  }, [persist]);
  const receiveFinished = useCallback(async (value: ImportJobResult) => {
    if (!mounted.current || completed.current.has(value.jobId)) return;
    completed.current.add(value.jobId);
    const job = jobs.current.get(value.jobId);
    lastMeta.current = { ...job?.meta, jobId: value.jobId, source: value.source, ...(value.source === 'slicerReport' ? { targetName: job?.meta.targetName ?? reportTarget.current } : {}) };
    setLastJob({ meta: lastMeta.current, progress: { ...(job?.progress ?? initialProgress(value.jobId)), state: value.state, counts: value.counts, scanComplete: value.scanComplete, archivesSkipped: value.archivesSkipped, inFlight: 0 } });
    jobs.current.delete(value.jobId); setResult(value); persist();
    // Failed or cancelled jobs can still have imported models and their tags.
    latest.current.refreshFiles(); latest.current.refreshFolders(); latest.current.refreshTags();
    latest.current.onAdded?.([...value.groups.imported, ...value.groups.importedNotPlaced].map(file => file.fileId));
    const archives = value.groups.archive.filter(a => a.state !== 'pending');
    if (archives.length || value.source === 'archive') {
      const otherFilesExtracted = archives.reduce((sum, a) => sum + a.otherFilesExtracted, 0);
      const companionsAssigned = archives.reduce((sum, a) => sum + a.companionsAssigned, 0);
      const companionsIgnored = archives.reduce((sum, a) => sum + a.companionsIgnored, 0);
      const counts = countsWithArchiveModels(value.counts, value.groups);
      // Detailed archive outcomes stay in the result dialog; the banner adds only
      // the location hint, but must remain visible when the job has problems.
      const jobHasProblems = value.state !== 'finished' || !!value.jobError || counts.skipped > 0 || counts.importedNotPlaced > 0 || archives.some(a => a.state === 'failed' || !!a.error || !!a.deleteError || a.existingSkipped > 0 || a.unsafeSkipped > 0 || a.blockedSkipped > 0);
      if (otherFilesExtracted > 0 || companionsAssigned > 0 || companionsIgnored > 0) setImportBanner({imported: counts.imported + counts.importedNotPlaced, duplicates: counts.duplicate, skipped: [], otherFilesExtracted, companionsAssigned, companionsIgnored, jobHasProblems});
    }
    const paths = value.groups.archive.filter(a => a.state === 'pending').map(a => a.path);
    if (!paths.length) return;
    try {
      const inspected = await api.inspectArchives(paths);
      if (!mounted.current) return;
      for (const path of paths) if (!parents.current.has(path)) parents.current.set(path, value.jobId);
      setPendingArchives(previous => {
        const known = new Set(previous?.map(a => a.path));
        return [...previous ?? [], ...inspected.filter(a => !known.has(a.path))];
      });
    } catch (e) { if (mounted.current) setError(toAppError(e)); }
  }, [persist]);
  const recover = useCallback(async (meta: ImportJobMeta) => {
    const before = jobs.current.get(meta.jobId)?.progress;
    const progress = await api.getImportState(meta.jobId);
    if (!mounted.current || completed.current.has(meta.jobId)) return;
    if (progress && terminal(progress.state)) {
      const value = await api.getImportResult(meta.jobId);
      if (value) await receiveFinished(value);
    } else if (progress && jobs.current.get(meta.jobId)?.progress === before) receiveProgress(progress);
    else if (!progress && jobs.current.get(meta.jobId)?.progress === before) { jobs.current.delete(meta.jobId); persist(); }
  }, [persist, receiveFinished, receiveProgress]);
  const track = useCallback(async (start: Promise<StartedImport>, meta: Omit<ImportJobMeta, 'jobId'>) => {
    setError(null);
    if (meta.source !== 'dropped') setArchiveDropTarget(null);
    try {
      const {jobId} = await start;
      if (!jobId || !mounted.current) return;
      // Very small jobs can finish before the start command returns its ID.
      if (completed.current.has(jobId)) {
        if (lastMeta.current?.jobId === jobId) lastMeta.current = {...meta, jobId};
        persist();
        setLastJob(previous => previous?.meta.jobId === jobId ? {...previous, meta: {...meta, jobId}} : previous);
        return;
      }
      jobs.current.set(jobId, { meta: {...meta, jobId}, progress: jobs.current.get(jobId)?.progress ?? initialProgress(jobId) });
      persist();
      await recover({...meta, jobId});
    } catch (e) { if (mounted.current) setError(toAppError(e)); }
  }, [persist, recover]);
  useEffect(() => {
    if (import.meta.env.VITE_TARGET === 'web') return;
    mounted.current = true;
    let disposed = false;
    let saved: ImportJobMeta[] = [];
    try {
      const parsed: unknown = JSON.parse(sessionStorage.getItem(storageKey) ?? '[]');
      if (Array.isArray(parsed)) saved = parsed.filter(m => m && typeof m.jobId === 'string' && ['files','folder','folderContents','dropped','splitter','slicerReport','archive','setupAdopt'].includes(m.source));
    } catch { /* Ignore stale session data. */ }
    for (const meta of saved) {
      if (!jobs.current.has(meta.jobId) && !completed.current.has(meta.jobId)) jobs.current.set(meta.jobId, {meta, progress: initialProgress(meta.jobId)});
    }
    const subscriptions = [api.onImportProgress(receiveProgress), api.onImportFinished(value => { void receiveFinished(value); })];
    // Subscribe before querying so neither registration nor a missed finish leaves a gap.
    void Promise.all(subscriptions).then(async () => {
      if (disposed) return;
      persist();
      await Promise.all(saved.map(recover));
    }).catch(e => { if (!disposed) setError(toAppError(e)); });
    return () => { disposed = true; mounted.current = false; for (const subscription of subscriptions) void subscription.then(off => off()).catch(console.error); };
  }, [persist, receiveProgress, receiveFinished, recover]);
  useEffect(() => {
    if (import.meta.env.VITE_TARGET === 'web') return;
    const subscription = getCurrentWebview().onDragDropEvent(event => {
      if (event.payload.type !== 'drop' || !latest.current.enabled || NativeDragState.isActive()) return;
      const target = latest.current.resolveDropTarget?.(event.payload.position) ?? { kind: 'none' };
      if (target.kind === 'invalid') latest.current.onDropRejected?.(target);
      else if (target.kind === 'folder') { setArchiveDropTarget(target.folder.path); void track(api.startDroppedImport(event.payload.paths, target.folder.id), {source: 'dropped', targetName: target.folder.name}); }
      else { setArchiveDropTarget(null); void track(api.startDroppedImport(event.payload.paths), {source: 'dropped'}); }
    });
    return () => { void subscription.then(off => off()).catch(console.error); };
  }, [track]);
  const active = [...jobs.current.values()].filter(j => !terminal(j.progress.state));
  const current = active.find(j => j.progress.state !== 'queued') ?? active[0] ?? lastJob;
  const cancel = async () => {
    if (!current || terminal(current.progress.state)) return;
    receiveProgress({...current.progress, state: 'cancelling'});
    try { await api.cancelImport(current.meta.jobId); } catch (e) { setError(toAppError(e)); await recover(current.meta); }
  };
  const startArchives = async (target: string, requests: ArchiveRequest[], deleteArchives: boolean) => {
    const grouped = new Map<string, ArchiveRequest[]>();
    for (const request of requests) {
      const parent = parents.current.get(request.path);
      if (!parent) throw new Error('Missing archive parent job');
      grouped.set(parent, [...grouped.get(parent) ?? [], request]);
    }
    for (const [parent, group] of grouped) {
      // Let dialog display submission errors; retain grants for unsubmitted groups.
      const started = await api.startArchiveImport(target, group, deleteArchives, parent);
      for (const request of group) parents.current.delete(request.path);
      setPendingArchives(previous => previous?.filter(a => !group.some(r => r.path === a.path)) ?? null);
      await track(Promise.resolve(started), {source: 'archive', targetName: target});
    }
    const unused = [...parents.current.keys()];
    if (unused.length) await api.discardArchiveImports(unused);
    parents.current.clear(); setPendingArchives(null);
  };
  return {
    jobId: current?.meta.jobId, meta: current?.meta, progress: current?.progress ?? null,
    result, queued: active.filter(j => j.progress.state === 'queued').length,
    jobActive: active.length > 0, error, cancel,
    dismiss: () => { lastMeta.current = null; setResult(null); setLastJob(null); setError(null); persist(); },
    importFiles: () => track(api.startImport('files', args.activeFolderId === 'all' ? args.rootFolderId : args.activeFolderId), {source: 'files', targetName: args.catalogBaseDir ? args.targetName ?? args.catalogBaseDir : undefined}),
    importFolderContents: () => track(api.startImport('folderContents', args.activeFolderId === 'all' ? args.rootFolderId : args.activeFolderId), {source: 'folderContents', targetName: args.catalogBaseDir ? args.targetName ?? args.catalogBaseDir : undefined}),
    // A file the system opened: the same job as a dropped file, vouched for by the backend through its id.
    importExternal: (sourceId: string) => track(addExternalToCatalog(sourceId, args.activeFolderId === 'all' ? args.rootFolderId : args.activeFolderId), {source: 'dropped', targetName: args.catalogBaseDir ? args.targetName ?? args.catalogBaseDir : undefined}),
    // A file named by a slicer report (it moves the file). The job events refresh the lists and show progress.
    importReport: (reportId: string, reportedPath: string, modelId: string) => {
      // The command returns only when the job is done, so the row's folder name is noted beforehand.
      reportTarget.current = args.catalogBaseDir ? args.targetName ?? args.catalogBaseDir : undefined;
      return api.importSlicerReport(reportId, reportedPath, modelId, args.activeFolderId === 'all' ? args.rootFolderId : args.activeFolderId);
    },
    importFolder: () => track(api.startImport('folder'), {source: 'folder'}),
    // Start errors reach the caller (the source folder dialog shows them); progress problems go to `error`.
    unreachableSources, emptySources, dismissUnreachableSources: () => { setUnreachableSources([]); setEmptySources([]); },
    importSourceFiles: async (paths: string[]) => {
      const started = await importSourceFiles(paths);
      setUnreachableSources(started.unreachable ?? []);
      setEmptySources(started.empty ?? []);
      if (!started.jobId) return;
      await track(Promise.resolve(started), {source: 'files', targetName: args.catalogBaseDir ?? undefined});
    },
    startArchives, pendingArchives, archiveDropTarget: pendingArchives ? archiveDropTarget : null,
    cancelArchives: async () => {
      try {
        if (pendingArchives?.length) {
          await api.discardArchiveImports(pendingArchives.map(a => a.path));
          const status = new Map(pendingArchives.map(a => [a.path, a.status]));
          setResult(previous => previous && ({ ...previous, groups: { ...previous.groups,
            archive: previous.groups.archive.map(a => a.state === 'pending' && status.has(a.path)
              ? { ...a, cancelled: true, noModels: status.get(a.path) === 'noModels' } : a),
          } }));
        }
        parents.current.clear(); setPendingArchives(null);
      }
      catch (e) { setError(toAppError(e)); }
    },
    mergeImported, importBanner, dismissImportBanner: () => setImportBanner(null),
  };
}
