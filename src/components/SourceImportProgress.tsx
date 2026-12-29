import { useEffect, useRef, useState } from 'react';
import { useT, useFormatCount } from '../i18n/LanguageContext';
import { ErrorText } from '../diagnostics/ErrorText';
import { displayName } from '../lib/displayName';
import { fillParams } from '../lib/errorMessage';
import type { AppError } from '../lib/errors';
import errorCodes from '../lib/errorCodes.json';
import { sourceImportFinished, type SourceImportJob } from '../lib/api/sourceImport';
import { catalogActionBase, catalogActionButton } from './CatalogActionDialog';

const primary = `${catalogActionBase} border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]`;
const focusRing = 'focus-visible:outline-2 focus-visible:outline-[var(--accent)]';
const box = 'rounded border px-3 py-2 text-small';
const REGISTERED: ReadonlySet<string> = new Set(errorCodes.registered);
// Maximum number of unreadable file names listed; the count above them stays exact.
const MAX_LISTED = 5;

interface Props {
  job: SourceImportJob & { params?: string[] };
  /** The job could not be followed any more (connection lost); the copy may still run on the server. */
  error: AppError | null;
  /** Name of the copied folder, for the "originals unchanged" sentence. */
  sourceName: string;
  onCancel: () => void;
  onClose: () => void;
}

/** Copy progress and result of one source import, shared by the folder picker and the new-files dialog. */
export function SourceImportProgress({ job, error, sourceName, onCancel, onClose }: Props) {
  const t = useT();
  const count = useFormatCount();
  const cancelRef = useRef<HTMLButtonElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const [expandedJob, setExpandedJob] = useState<string | null>(null);
  const ended = error !== null || sourceImportFinished(job);
  const cancelling = job.state === 'cancelling';

  // The button that started the copy is gone; keep focus inside the dialog on the next useful control.
  useEffect(() => { (ended ? closeRef : cancelRef).current?.focus(); }, [ended]);

  const percent = job.total > 0 ? Math.min(100, Math.round(job.done / job.total * 100)) : 0;
  const imported = job.files.filter(f => f.state === 'imported').length;
  const duplicates = job.files.filter(f => f.state === 'duplicate').length;
  const invalid = job.files.filter(f => f.state === 'invalid');
  const collapsed = invalid.length > MAX_LISTED && expandedJob !== job.jobId;
  const originals = t('sfiDoneKept').replace('{name}', displayName(sourceName));
  const fill = (text: string) => text.replace('{done}', String(job.done)).replace('{total}', String(job.total));
  const params = job.params?.map(displayName) ?? [];
  const detail = job.kind === 'sourceImportWriteFailed' && params.length >= 1 ? t('errSourceImportWriteFailed')
    : job.kind === 'sourceFolderDisconnected' && params.length >= 2 ? t('errSourceFolderDisconnected')
    : job.kind === 'sourceFolderDisconnected' && params.length === 1 ? t('sfiUnavailable')
    : job.kind === 'sourceFolderUnreadable' && params.length >= 2 ? t('sfiReadFailed')
    : job.kind === 'sourceFolderMoved' && params.length >= 2 ? t('sfiMoved')
    : params.length === 1 && job.kind === 'catalogRootNotMounted' ? t('errCatalogRootNotMounted')
    : params.length === 1 && job.kind === 'sourceFolderMoved' ? t('errSourceFolderMissing')
    : params.length === 1 && job.kind === 'sourceFolderUnreadable' ? t('errSourceFolderUnreadable')
    : params.length === 1 && job.kind === 'sourceFolderDisconnected' ? t('impSourceUnreachable')
    : null;
  // Older jobs carry only a code. Unknown failures still get a plain sentence.
  const failure: AppError | null = job.state === 'failed'
    ? { message: detail ? fillParams(detail, params) : job.kind && REGISTERED.has(job.kind) ? job.kind
      : t(job.kind === 'restart_required' ? 'webUploadRestart' : 'webUploadFailed'), unexpected: false }
    : null;

  return (
    <>
      <div className={`${box} border-[var(--line)] bg-[var(--panel-2)]`}>{t('sfpCopyNote')}</div>
      {!ended && (
        <div aria-live="polite" aria-atomic="true">
          <p className="text-small font-semibold tabular-nums">
            {cancelling ? t('sfiStopping') : job.total === 0 ? t('sfiPreparing') : fill(t('sfiProgress'))}
          </p>
          {job.current && !cancelling && <p className="text-small text-[var(--ink-2)] [overflow-wrap:anywhere]">{t('sfiCurrent').replace('{name}', displayName(job.current))}</p>}
        </div>
      )}
      {!ended && (
        <div role="progressbar" aria-label={t('sfiBarLabel')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}
          className="h-2 overflow-hidden rounded-full bg-[var(--line)]">
          <div className="h-full bg-[var(--accent)]" style={{ width: `${percent}%` }} />
        </div>
      )}
      {error && <p role="alert" className="text-small text-[var(--crit)] whitespace-pre-wrap [overflow-wrap:anywhere]"><ErrorText error={error} /></p>}
      {!error && job.state === 'completed' && job.total === 0 && (
        <div role="status" className={`${box} border-[var(--warn)] bg-[var(--warn-soft)]`}>
          {displayName(sourceName)} – {t(job.empty ? 'impEmptyFolder' : 'sfiNoFiles')}
        </div>
      )}
      {!error && job.state === 'completed' && job.total > 0 && (
        <div role="status" className={`${box} border-[var(--good)] bg-[var(--good-soft)]`}>
          <b className="font-semibold">{t('sfiDoneTitle')}</b> {count(t('sfiDoneCopied'), imported)}
          {duplicates > 0 && <> {count(t('sfiDoneSkipped'), duplicates)}</>} {originals}
          {job.empty && <> {t('impEmptyFolder')}</>}
        </div>
      )}
      {!error && job.state === 'cancelled' && (
        <div role="status" className={`${box} border-[var(--warn)] bg-[var(--warn-soft)]`}>
          <b className="font-semibold">{t('sfiCancelledTitle')}</b> {fill(t('sfiCancelledText'))} {originals}
        </div>
      )}
      {!error && failure && (
        <div role="alert" className={`${box} border-[var(--crit)] bg-[var(--crit-soft)]`}>
          <b className="font-semibold">{t('sfiFailedTitle')}</b>{' '}
          <span className="whitespace-pre-wrap [overflow-wrap:anywhere]">{params.length === 1 && job.kind?.startsWith('sourceFolder') && <>{params[0]} – </>}<ErrorText error={failure} /></span>{' '}
          {!(detail && job.kind === 'sourceFolderDisconnected') && t('sfiFailedKept')}
        </div>
      )}
      {ended && !!job.skipped && <p className="text-small">{t('sfiScanSkipped').replace('{count}', String(job.skipped))}</p>}
      {ended && invalid.length > 0 && (
        <div className="text-small">
          <p>{count(t('sfiDoneInvalid'), invalid.length)}</p>
          <ul className="max-h-60 overflow-y-auto list-disc pl-5 font-code [overflow-wrap:anywhere]">
            {(collapsed ? invalid.slice(0, MAX_LISTED) : invalid).map(f => <li key={f.uploadId}>{displayName(f.name)}{f.kind === 'source_changed' && <> – {t('sfiSourceChanged')}</>}</li>)}
          </ul>
          {collapsed && (
            <div className="flex flex-wrap items-center gap-2">
              <span>{fillParams(t('sfiMoreFiles'), [String(invalid.length - MAX_LISTED)])}</span>
              <button type="button" className={`${catalogActionButton} ${focusRing}`} onClick={() => setExpandedJob(job.jobId)}>
                {t('sfiShowAll')}
              </button>
            </div>
          )}
        </div>
      )}
      <div className="flex flex-wrap justify-end gap-2">
        {ended
          ? <button ref={closeRef} type="button" className={`${primary} ${focusRing}`} onClick={onClose}>{t('sfpClose')}</button>
          // aria-disabled instead of disabled: a disabled button would drop the focus the user just had on it.
          : <button ref={cancelRef} type="button" className={`${catalogActionButton} ${focusRing}`} aria-disabled={cancelling || undefined}
            onClick={() => { if (!cancelling) onCancel(); }}>{cancelling ? t('sfiStopping') : t('sfiStop')}</button>}
      </div>
    </>
  );
}
