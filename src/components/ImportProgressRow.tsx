import { displayName } from '../lib/displayName';
import { useRef, useState } from 'react';
import { useLanguage, useT, useFormatCount } from '../i18n/LanguageContext';
import type { ImportJobResult, ImportProgress } from '../types';
import type { ImportJobMeta } from '../hooks/useFileImport';
import { ReportProblemLink } from '../diagnostics/ReportProblemLink';
import { firstImportIssue, ImportResultDialog } from './ImportResultDialog';
import { countsWithArchiveModels } from '../lib/importCounts';
import './import.css';
interface Props {
  progress: ImportProgress;
  meta: ImportJobMeta;
  result: ImportJobResult | null;
  queued: number;
  onCancel: () => void | Promise<void>;
  onDismiss: () => void;
  onSelectModel?: (id: string) => void;
  // Opens the "recently added" view; offered only when the job added models.
  onShowNew?: () => void;
}
export function ImportProgressRow({ progress: p, meta, result, queued, onCancel, onDismiss, onSelectModel, onShowNew }: Props) {
  const t = useT();
  const formatCount = useFormatCount(); const { language } = useLanguage();
  const n = (value: number) => new Intl.NumberFormat(language).format(value);
  const [cancelRequested, setCancelRequested] = useState(false);
  const [details, setDetails] = useState(false);
  const detailsRef = useRef<HTMLButtonElement>(null);
  const state = result?.state ?? p.state;
  const archivesSkipped = result?.archivesSkipped ?? p.archivesSkipped;
  const ended = ['finished', 'cancelled', 'failed'].includes(state);
  const cancelling = !ended && (cancelRequested || state === 'cancelling');
  const counts = result ? countsWithArchiveModels(result.counts, result.groups) : p.counts;
  // Models imported but not moved to the target folder are still in the catalog.
  const importedTotal = counts.imported + counts.importedNotPlaced;
  const source = t(meta.source === 'folderContents' ? 'impFolderContents' : meta.source === 'files' ? 'impFiles' : meta.source === 'dropped' ? 'impDropped' : meta.source === 'splitter' ? 'impSplitter' : meta.source === 'slicerReport' ? 'impSlicerReport' : meta.source === 'archive' ? 'impArchive' : 'impFolder');
  const target = meta.targetName ? t('impTarget').replace('{name}', displayName(meta.targetName)) : t('impStay');
  // Skipped or unplaced files must not look like plain success; the chip text changes too so colour is not the only cue.
  const issue = result && firstImportIssue(result, t);
  const withIssues = state === 'finished' && (!!issue || counts.skipped > 0 || counts.importedNotPlaced > 0);
  // Imported under a numbered name, because the folder already has a file of that name.
  const savedAs = result?.groups.imported.flatMap(file => file.savedAs ?? []) ?? [];
  const status = t(withIssues ? 'impFinishedWithIssues' : ({ queued: 'impQueued', scanning: 'impScanning', importing: 'impImporting', placing: 'impPlacing', cancelling: 'impCancelling', finished: 'impFinished', cancelled: 'impCancelled', failed: 'impFailed' } as const)[state]);
  const title = state === 'scanning' ? t('impSearching') : state === 'placing' ? t('impMoving').replace('{name}', displayName(meta.targetName ?? '')) : state === 'finished' ? formatCount(t('impModelsImported'), importedTotal) : state === 'cancelled' ? formatCount(t(result?.scanComplete === false ? 'impSearchStopped' : 'impStopped'), result?.scanComplete === false ? counts.known : counts.known - (result?.groups.skipped.filter(s => s.reason === 'notStarted').length ?? 0)) : state === 'failed' ? displayName(result?.jobError?.message ?? '') : target;
  const fraction = t(state === 'placing' ? 'impPlaced' : 'impOf').replace('{done}', n(p.done)).replace('{total}', n(p.total ?? counts.known));
  const duration = `${Math.floor(p.elapsedMs / 60000)}:${String(Math.floor(p.elapsedMs / 1000) % 60).padStart(2, '0')}`;
  const message = state === 'scanning' ? `${formatCount(t('impFound'), p.found)}${p.current ? ` · ${displayName(p.current)}` : ''}` : state === 'finished' ? t('impDuration').replace('{time}', duration) : state === 'cancelled' ? t('impSaved') : state === 'failed' ? formatCount(t('impFailureHelp'), counts.imported + counts.importedNotPlaced) : `${fraction}${p.current ? ` · ${displayName(p.current)}` : ''}`;
  return <>
    <section className={`import-row ${state === 'finished' ? (withIssues ? 'warn-done' : 'done') : state === 'cancelled' ? 'cancel' : state === 'failed' ? 'fail' : ''}`} role="status" aria-live="polite">
      <div className="import-title"><span className="import-chip">{status}</span><span>{source} · {title}</span>{queued > 0 && <span className="import-queue">{formatCount(t('impWaitMany'), queued)}</span>}</div>
      <div className="import-actions">{ended ? <>{onShowNew && importedTotal > 0 && <button onClick={() => { onShowNew(); onDismiss(); }}>{t('importShowNew')}</button>}<button ref={detailsRef} onClick={() => setDetails(true)}>{t('impDetails')}</button>{state === 'failed' && <ReportProblemLink />}<button onClick={onDismiss}>{t('impClose')}</button></> : <button disabled={cancelling} onClick={() => { setCancelRequested(true); void onCancel(); }}>{cancelling ? t('impCancelling') : t('impCancel')}</button>}</div>
      <div className={`import-bar ${state === 'scanning' || state === 'queued' ? 'indeterminate' : ''}`} role="progressbar" aria-label={status} aria-valuemin={0} aria-valuemax={p.total ?? counts.known} aria-valuenow={state === 'scanning' || state === 'queued' ? undefined : p.done}><i style={state === 'scanning' || state === 'queued' ? undefined : {width: `${Math.min(100, (state === 'finished' ? 1 : p.done / Math.max(1, p.total ?? counts.known)) * 100)}%`}} /></div>
      <div className="import-meta">{state === 'failed' && result?.scanComplete === false && <>{formatCount(t('impSearchStopped'), counts.known)} · </>}{message}</div>
      {issue && <div className="import-meta">{displayName(issue)}</div>}
      {savedAs.length > 0 && <div className="import-meta">{formatCount(t('undoRestoreRenamed'), savedAs.length)} {displayName(savedAs.slice(0, 3).join(', '))}{savedAs.length > 3 && ' …'}</div>}
      {state === 'finished' && archivesSkipped > 0 && <div className="import-meta">{formatCount(t('impArchivesSkipped'), archivesSkipped).replace('{import}', t('import')).replace('{files}', t('importFilesOption'))}</div>}
      <div className="import-counts">{([[importedTotal, 'impImported'], [counts.duplicate, 'impDuplicate'], [counts.skipped, 'impSkipped'], [counts.importedNotPlaced, 'impOfWhichNotPlaced'], [p.inFlight, 'impInFlight']] as const).map(([value, key]) => (value > 0 || key === 'impImported') && <span key={key} className={key === 'impSkipped' ? 'crit' : key === 'impDuplicate' || key === 'impOfWhichNotPlaced' ? 'warn' : undefined}><b>{n(value)}</b> {t(key)}</span>)}</div>
    </section>
    {details && result && <ImportResultDialog result={result} onClose={() => setDetails(false)} returnFocus={detailsRef} onSelectModel={onSelectModel} onShowNew={onShowNew && (() => { onShowNew(); onDismiss(); })} />}
  </>;
}
