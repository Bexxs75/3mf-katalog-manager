import { displayName } from '../lib/displayName';
import { Icon } from './Icon';
import { useModalDialog } from '../hooks/useModalDialog';
import { Fragment, useEffect, useMemo, useRef, useState } from 'react';
import { useLanguage, useT, useFormatCount } from '../i18n/LanguageContext';
import { formatDateTime, formatDurationMinutes, formatLengthMm, formatStockG } from '../i18n/format';
import { useCanEditMetadata } from '../lib/webSession';
import { toAppError, type AppError } from '../lib/errors';
import { getPrinterJobThumbnail, previewPrinterBatch, setPrinterJobFailure } from '../lib/api/printerLink';
import type { PrinterLinkState } from '../hooks/usePrinterLink';
import type { FilamentSpool, JobDecision, JobPreview, PrinterJob } from '../types';
import { ModelPicker, type ModelOption } from './ModelPicker';
import { SpoolPicker } from './SpoolPicker';
import { ErrorText } from '../diagnostics/ErrorText';
import { PrintFailureReasonField } from './PrintFailureReasonField';

interface Props {
  open: boolean;
  jobs: PrinterJob[];
  stockError?: AppError | null;
  spools: FilamentSpool[];
  models: ModelOption[];
  link: PrinterLinkState;
  onClose: () => void;
  /** After a successful booking (reload spools/catalog). */
  onBooked: () => void;
}

interface RowState {
  fileId: string | null;
  /** Why a print that ended early failed; optional, never preselected. */
  reason: string | null;
  note: string;
}

function Thumb({ job }: { job: PrinterJob }) {
  const [src, setSrc] = useState<string | null>(null);
  // Fetching makes the server contact the printer, so read-only sessions skip it and show the placeholder.
  const mayFetch = useCanEditMetadata();
  useEffect(() => {
    let alive = true;
    if (job.hasThumbnail && mayFetch) getPrinterJobThumbnail(job.id).then((b) => alive && b && setSrc(`data:image/png;base64,${b}`)).catch(() => undefined);
    return () => { alive = false; };
  }, [job.id, job.hasThumbnail, mayFetch]);
  return src ? (
    <img src={src} alt="" className="w-14 h-14 rounded-md object-cover border border-[var(--line)]" />
  ) : (
    <div aria-hidden className="w-14 h-14 rounded-md border border-[var(--line)] bg-[var(--panel-2)]" />
  );
}

const stripExt = (name: string) => name.replace(/\.(b?gcode)$/i, '');

export function PrinterJobsDialog({ open, jobs, stockError, spools: allSpools, models, link, onClose, onBooked }: Props) {
  const t = useT();
  const formatCount = useFormatCount();
  // Only filament can be deducted: resin bottles are neither suggestion
  // nor choice (the backend rejects them on confirm anyway).
  const spools = useMemo(() => allSpools.filter((s) => s.kind !== 'resin'), [allSpools]);
  const { language } = useLanguage();
  const [details, setDetails] = useState<Record<string, RowState>>({});
  const [picking, setPicking] = useState<string | null>(null);
  // Anchor of the model button just clicked, set in onClick (there is one
  // button per job).
  const modelAnchorRef = useRef<HTMLElement | null>(null);
  const [failed, setFailed] = useState(0);
  const [actionError, setActionError] = useState<AppError | null>(null);
  // Jobs with a running request, against double clicks and "Confirm all" in between.
  const [pending, setPending] = useState<Set<string>>(new Set());

  // A missing override follows the current suggestion. Explicit null skips the slot.
  const [choices, setChoices] = useState<Record<string, Record<number, string | null>>>({});
  const spoolById = useMemo(() => new Map(spools.map((s) => [s.id, s])), [spools]);
  const selection = useMemo(() => {
    const ids = new Map<string, (string | null)[]>();
    const decisions: JobDecision[] = [];
    for (const job of jobs) {
      const manual = choices[job.id];
      const slots = job.slots?.length ? job.slots : null;
      const selected = (slots ?? [job]).map((line, i) => {
        const id = manual && i in manual ? manual[i] : line.suggestedSpoolId;
        return id && spoolById.has(id) && slots?.[i].grams !== 0 ? id : null;
      });
      ids.set(job.id, selected);
      if (selected.some(Boolean)) decisions.push({
        jobId: job.id, fileId: null,
        ...(slots ? { slotSpoolIds: selected } : { spoolId: selected[0]! }),
      });
    }
    return { ids, decisions, open };
  }, [jobs, spoolById, choices, open]);

  // Only the first batch row starts with the same stock as a standalone booking.
  const [single, setSingle] = useState<{ selection: typeof selection; id: string }>();
  const focused = single?.selection === selection ? single : undefined;
  const request = useMemo(() => ({
    ...selection,
    decisions: focused ? selection.decisions.filter(d => d.jobId === focused.id) : selection.decisions,
  }), [selection, focused]);

  const generation = useRef(0);
  const [preview, setPreview] = useState<{ selection: typeof request; plans: Map<string, JobPreview[]> }>();
  useEffect(() => {
    const current = ++generation.current;
    if (!request.open || !request.decisions.length) return;
    setActionError(null);
    previewPrinterBatch(request.decisions).then((batch) => {
      if (generation.current !== current) return;
      if (batch.length !== request.decisions.length ||
          request.decisions.some(({ jobId }, i) => batch[i]?.length !== request.ids.get(jobId)?.length)) return;
      const plans = new Map(request.decisions.map(({ jobId }, i) => [jobId, batch[i]]));
      setPreview({ selection: request, plans });
    }).catch((e) => {
      if (generation.current === current) setActionError(toAppError(e));
    });
    return () => { generation.current++; };
  }, [request]);

  const plans = preview?.selection === request ? preview.plans : undefined;
  const rows = Object.fromEntries(jobs.map((job) => {
    const lines = selection.ids.get(job.id)!.map((spoolId, i) => ({
      spoolId, grams: job.slots?.[i]?.grams ?? null, materialMismatch: false,
      ...plans?.get(job.id)?.[i],
    }));
    const row = details[job.id] ?? { fileId: job.modelMatch?.fileId ?? null, reason: null, note: '' };
    return [job.id, { ...row, lines }];
  }));

  const dialogRef = useModalDialog({ open, onClose });

  const modelById = useMemo(() => new Map(models.map((m) => [m.id, m])), [models]);

  if (!open) return null;

  const withPending = async (ids: string[], run: () => Promise<void>) => {
    setPending((p) => new Set([...p, ...ids]));
    try {
      await run();
    } finally {
      setPending((p) => {
        const next = new Set(p);
        ids.forEach((id) => next.delete(id));
        return next;
      });
    }
  };

  const setSpool = (job: PrinterJob, index: number, spoolId: string | null) => {
    setActionError(null);
    setChoices((prev) => ({ ...prev, [job.id]: { ...prev[job.id], [index]: spoolId } }));
  };

  /** Saves the optional reason of a print that ended early. It runs before the decision, which closes the print. */
  const saveReason = async (jobId: string) => {
    const row = rows[jobId];
    if (!row?.reason) return;
    await setPrinterJobFailure(jobId, row.reason, row.reason === 'other' ? row.note : null);
  };
  /** Whether a reason is waiting; checked first so a decision without one stays a single, immediate call. */
  const hasReason = (jobId: string) => !!rows[jobId]?.reason && jobs.find((j) => j.id === jobId)?.outcome === 'partial';

  const confirmJobs = (jobId?: string) => {
    if (!plans || pending.size || (jobId && request.decisions[0]?.jobId !== jobId)) return;
    const decisions = (jobId ? request.decisions.slice(0, 1) : request.decisions)
      .map((d) => ({ ...d, fileId: rows[d.jobId].fileId }));
    if (decisions.length === 0) return;
    const confirmIds = decisions.map((d) => d.jobId);
    return withPending(confirmIds, async () => {
      setActionError(null);
      setFailed(0);
      try {
        for (const id of confirmIds) if (hasReason(id)) await saveReason(id);
        const r = await link.confirmJobs(decisions);
        setFailed(r.failed);
        if (r.confirmed > 0) onBooked();
      } catch (e) {
        setFailed(0);
        setActionError(toAppError(e));
      }
    });
  };

  const ignore = (jobId: string) =>
    withPending([jobId], async () => {
      setActionError(null);
      try {
        if (hasReason(jobId)) await saveReason(jobId);
        await link.ignoreJob(jobId);
      } catch (e) {
        setActionError(toAppError(e));
      }
    });

  const selected = (row: typeof rows[string]) => row.lines.filter((line) => line.spoolId);
  const bookable = selection.decisions;
  const chosen = plans && !focused ? bookable.flatMap(({ jobId }) => selected(rows[jobId])) : [];
  const total = chosen.reduce((s, line) => s + (line.grams ?? 0), 0);
  const restBySpool = new Map<string, number>();
  for (const r of chosen) {
    const deductions = r.deductions ?? [{ spoolId: r.spoolId as string, grams: r.grams ?? 0 }];
    for (const { spoolId, grams } of deductions) {
      const start = restBySpool.get(spoolId) ?? spoolById.get(spoolId)?.remainingWeightG ?? 0;
      restBySpool.set(spoolId, Math.max(0, start - grams));
    }
  }
  const restText = [...restBySpool.values()].map((g) => formatStockG(Math.round(g * 10) / 10, language)).join(', ');
  const allConfirmDisabled = !plans || bookable.length === 0 || pending.size > 0;
  const refreshError = stockError ?? link.error;
  const multiplePrinters = new Set(jobs.map((j) => j.printerId)).size > 1;

  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/50 p-4" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="printer-jobs-title"
        tabIndex={-1}
        className="w-full max-w-[1040px] max-h-[90vh] flex flex-col rounded-[10px] border border-[var(--line-strong)] bg-[var(--panel)] shadow-[var(--shadow)] outline-none"
      >
        <div className="flex items-start justify-between gap-4 px-[18px] py-4 border-b border-[var(--line)]">
          <div>
            <h2 id="printer-jobs-title" className="text-title font-semibold">{t('printerJobsDialogTitle')}</h2>
            <p className="text-body text-[var(--ink-2)]">{t('printerJobsDialogHint')}</p>
          </div>
          <button type="button" aria-label={t('printersClose')} onClick={onClose} className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] text-[var(--ink-2)] cursor-pointer"><Icon name="close" size={14} /></button>
        </div>

        <div className="flex-1 overflow-y-auto">
          {!jobs.length && <div role="status" className="px-[18px] py-3 text-body">
            {refreshError ? <ErrorText error={refreshError} />
              : link.unavailable ? t('pmWebUnavailableBody') : t('loadingPreview')}
          </div>}
          {jobs.map((job, i) => {
            const row = rows[job.id];
            if (!row) return null;
            const active = selected(row);
            const model = row.fileId ? modelById.get(row.fileId) ?? (job.modelMatch?.fileId === row.fileId ? { id: row.fileId, name: job.modelMatch.fileName } : undefined) : undefined;
            const isSuggestedModel = !!model && job.modelMatch?.fileId === model.id;
            const showHeader = i === 0 || jobs[i - 1].printerId !== job.printerId;
            const busy = pending.has(job.id);
            const needsPreview = active.length > 0 && (request.decisions[0]?.jobId !== job.id || (!plans && !!actionError));
            const chip =
              job.outcome === 'completed'
                ? <span className="tabular-nums text-caption font-semibold px-1.5 py-0.5 rounded bg-[var(--good-soft)] text-[var(--good)]">{t('printerJobCompleted')}</span>
                : <span className="tabular-nums text-caption font-semibold px-1.5 py-0.5 rounded bg-[var(--warn-soft)] text-[var(--warn)]">
                    {job.partialPercent !== null ? t('printerJobPartialPercent').replace('{percent}', () => String(job.partialPercent)) : t('printerJobPartial')}
                  </span>;
            return (
              <Fragment key={job.id}>
                {showHeader && multiplePrinters && (
                  <div className="px-[18px] pt-3 ui-label text-[var(--ink-3)]">{job.printerName}</div>
                )}
                <div className="grid grid-cols-[56px_minmax(160px,1.3fr)_100px_minmax(160px,1fr)_minmax(180px,1.1fr)_120px] gap-3.5 px-[18px] py-3.5 border-b border-[var(--line)] items-start">
                  <Thumb job={job} />
                  <div className="min-w-0">
                    <div className="font-semibold text-body break-words">{displayName(stripExt(job.fileName))}</div>
                    <div className="font-medium tabular-nums text-caption text-[var(--ink-3)] mt-0.5">
                      {formatDateTime(job.endedAt, language)} · {t('printerJobsMinutes').replace('{min}', () => formatDurationMinutes(job.printDurationS, language))}
                    </div>
                    <div className="mt-1.5">{chip}</div>
                    {job.outcome === 'partial' && (
                      <PrintFailureReasonField
                        className="mt-2"
                        reason={row.reason}
                        note={row.note}
                        hint={t('pfHint')}
                        disabled={busy}
                        onChange={(reason, note) => setDetails((r) => ({ ...r, [job.id]: { fileId: row.fileId, reason, note } }))}
                      />
                    )}
                  </div>
                  <div className="col-span-2 grid grid-cols-[100px_1fr] gap-3.5">
                    {row.lines.map((line, index) => {
                      const slot = job.slots?.[index];
                      const slotName = slot && t('filamentGroupSlot').replace('{n}', String(index + 1));
                      const material = slot ? slot.material : job.material;
                      const suggestion = slot ? slot.suggestedSpoolId : job.suggestedSpoolId;
                      const spool = line.spoolId ? spoolById.get(line.spoolId) : undefined;
                      return (
                        <Fragment key={index}>
                          <div className="tabular-nums text-title font-semibold">
                            {slot && <small className="block text-caption break-words">{[slotName, material, slot.color].filter(Boolean).join(' · ')}</small>}
                            {line.grams !== null ? formatStockG(line.grams, language) : '–'}
                            {!slot && <small className="block text-caption font-normal text-[var(--ink-3)]">{formatLengthMm(job.usedMm, language)}</small>}
                          </div>
                          <div className="flex flex-col gap-1 min-w-0">
                            {slot?.grams !== 0 && <SpoolPicker spools={spools} value={line.spoolId} onChange={(id) => setSpool(job, index, id)} label={[slotName, t('printerJobsColSpool')].filter(Boolean).join(' · ')} placeholder={t('printerJobChooseSpool')} />}
                            {spool && line.deductions && line.deductions.length > 1 && (
                              <span className="text-small">
                                {t('printerJobSplit')
                                  .replace('{n}', String(line.deductions.length))
                                  .replace('{parts}', line.deductions.map((part) => formatStockG(part.grams, language)).join(' + '))}
                              </span>
                            )}
                            {spool && line.deductions?.length === 1 && line.deductions[0].spoolId !== spool.id && (
                              <span className="text-small">
                                {t('printerJobReplacement').replace('{grams}', formatStockG(line.deductions[0].grams, language))}
                              </span>
                            )}
                            {spool && !!line.missingG && (
                              <span className="text-small text-[var(--warn)]">
                                <Icon name="warning" size={14} /> {t('printerJobShortage').replace('{grams}', formatStockG(line.missingG, language))}
                              </span>
                            )}
                            {line.materialMismatch && spool && material ? (
                              <span className="text-small text-[var(--warn)]"><Icon name="warning" size={14} /> {t('printerJobMaterialWarning').replace('{job}', () => material as string).replace('{spool}', () => spool.material)}</span>
                            ) : line.spoolId && line.spoolId === suggestion ? (
                              <span className="text-caption text-[var(--ink-3)]">{t('printerJobLoadedIn').replace('{printer}', () => job.printerName)}</span>
                            ) : null}
                            {slot && spool && <button type="button" className="self-start text-caption text-[var(--ink-2)] hover:underline" onClick={() => setSpool(job, index, null)}>{t('printerJobSkipSlot')}</button>}
                          </div>
                        </Fragment>
                      );
                    })}
                  </div>
                  <div className="relative flex flex-col gap-1">
                    <button
                      type="button"
                      onClick={(e) => {
                        modelAnchorRef.current = e.currentTarget;
                        setPicking(picking === job.id ? null : job.id);
                      }}
                      className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] flex items-center gap-2 rounded-md border border-dashed border-[var(--line-strong)] px-2 py-1.5 text-small text-left cursor-pointer"
                    >
                      {model ? (
                        <>
                          <span className={isSuggestedModel && job.modelMatch?.sure ? 'text-[var(--good)]' : 'text-[var(--ink-3)]'}>
                            {isSuggestedModel && job.modelMatch?.sure  ? <Icon name="check" size={14} /> : '?'}
                          </span>
                          <span className="truncate">{displayName(model.name)}</span>
                          <span className="ml-auto font-medium tabular-nums text-caption text-[var(--ink-3)]">{t('printerJobModelChange')}</span>
                        </>
                      ) : (
                        <>
                          <span className="text-[var(--ink-3)]">{t('printerJobModelNone')}</span>
                          <span className="ml-auto font-medium tabular-nums text-caption text-[var(--ink-3)]">{t('printerJobModelChoose')}</span>
                        </>
                      )}
                    </button>
                    <span className="text-caption text-[var(--ink-3)]">
                      {model ? (isSuggestedModel && !job.modelMatch?.sure ? t('printerJobModelUnsureHint') : t('printerJobModelSureHint')) : t('printerJobModelNoneHint')}
                    </span>
                    {picking === job.id && (
                      <ModelPicker
                        models={models}
                        anchorRef={modelAnchorRef}
                        onClose={() => setPicking(null)}
                        onChange={(fileId) => {
                          setDetails((r) => ({ ...r, [job.id]: { reason: row.reason, note: row.note, fileId } }));
                          setPicking(null);
                        }}
                      />
                    )}
                  </div>
                  <div className="flex flex-col gap-1.5">
                    <button
                      type="button"
                      disabled={pending.size > 0 || (!needsPreview && (!plans || !active.length || active.some((line) => line.grams === null)))}
                      onClick={() => needsPreview ? setSingle({ selection, id: job.id }) : confirmJobs(job.id)}
                      className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] h-7 px-2 rounded-md border border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)] text-small font-semibold cursor-pointer disabled:opacity-50"
                    >
                      {needsPreview ? t('printerJobPreviewSingle') : t('printerJobConfirm')}
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => ignore(job.id)}
                      className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] h-7 px-2 text-small text-[var(--ink-2)] cursor-pointer disabled:opacity-50"
                    >
                      {t('printerJobIgnore')}
                    </button>
                  </div>
                </div>
              </Fragment>
            );
          })}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 px-[18px] py-3 bg-[var(--panel-2)] rounded-b-[10px]">
          <span className="text-body text-[var(--ink-2)]">
            {focused ? null : !plans && bookable.length ? '–' : t('printerJobsTotal')
              .replace('{grams}', () => formatStockG(Math.round(total * 10) / 10, language))
              .replace('{rest}', () => restText || '–')}
            {failed > 0 && <span className="block text-[var(--crit)]">{formatCount(t('printerJobsConfirmFailed'), failed)}</span>}
            {actionError && (
              <span role="alert" className="block text-[var(--crit)]">
                {t('printerConnectionActionFailed').replace('{message}', '')}
                <ErrorText error={actionError} />
              </span>
            )}
          </span>
          <div className="flex gap-2.5">
            <button type="button" onClick={onClose} className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] h-8 px-3 rounded-md border border-[var(--line-strong)] text-small cursor-pointer">
              {t('printerJobsLater')}
            </button>
            <button
              type="button"
              disabled={!focused && allConfirmDisabled}
              onClick={() => focused ? setSingle(undefined) : confirmJobs()}
              className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] h-8 px-3 rounded-md border border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)] text-small font-bold cursor-pointer disabled:opacity-50"
            >
              {focused ? t('printerJobsPreviewAll') : t('printerJobsConfirmAll').replace('{count}', () => String(bookable.length))}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
