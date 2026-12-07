import { useCallback, useEffect, useRef, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { toAppError, type AppError } from '../../lib/errors';
import {
  approveAiProposal, dismissAiProposal, getAiStatus, listAiProposals, onAiChanged, openAiResult, rejectAiProposal,
  type AiProposal, type AiProposalKind, type AiRunResult, type SplitOpResponse, type SplitOpResults, type SplitOutput, type SplitProgress,
} from '../../lib/api/splitter';
import { catalogActionButton } from '../CatalogActionDialog';
import { colorSplitResult } from './ColorSplitPanel';
import { fileResult, OperationStatus, type TextKey } from './useSplitOperation';

const kindTexts: Record<AiProposalKind, TextKey> = {
  cut: 'aiProposalKindCut', fit: 'aiProposalKindFit', connectors: 'aiProposalKindConnectors',
  repair: 'aiProposalKindRepair', color_split: 'aiProposalKindColorSplit',
};

/** The result of an approved proposal as the window shows a tool result; null when it produced no files. */
function toOutput(kind: AiProposalKind, run: AiRunResult): SplitOutput | null {
  const response = { sessionId: run.sessionId, result: run.result, files: run.files, fileInfo: run.fileInfo };
  return kind === 'color_split'
    ? colorSplitResult(response as SplitOpResponse<SplitOpResults['color_split']>)
    : fileResult(response as SplitOpResponse<unknown>);
}

/**
 * What a connected AI program proposes for the open model. Nothing runs before the user approves it
 * here; the AI's own words are shown as plain text and marked as such.
 */
export function AiProposalsPanel({ fileId, disabled, onBusy, onRun, onResult }: {
  fileId: string;
  disabled?: boolean;
  onBusy: (busy: boolean) => void;
  /** The proposal whose approved run is going on now (null when none), so the window's cancel reaches it. */
  onRun?: (proposalId: string | null) => void;
  onResult: (result: SplitOutput) => void;
}) {
  const t = useT();
  const [enabled, setEnabled] = useState(false);
  const [proposals, setProposals] = useState<AiProposal[]>([]);
  const [working, setWorking] = useState<string | null>(null);
  const [progress, setProgress] = useState<SplitProgress | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const mounted = useRef(true);

  const reload = useCallback(async () => {
    try {
      const [status, list] = await Promise.all([getAiStatus(), listAiProposals()]);
      if (!mounted.current) return;
      setEnabled(!!status?.enabled);
      setProposals(list ?? []);
    } catch { /* The list is a convenience; a failed refresh keeps what is shown. */ }
  }, []);

  useEffect(() => {
    mounted.current = true;
    void reload();
    let stop: (() => void) | undefined;
    let gone = false;
    void (async () => {
      try {
        const un = await onAiChanged(() => { void reload(); });
        if (gone) un?.(); else stop = un;
      } catch { /* No event bus: the list refreshes after each action instead. */ }
    })();
    return () => { mounted.current = false; gone = true; stop?.(); };
  }, [reload]);

  const mine = proposals.filter(p => p.fileId === fileId);
  if (!enabled && mine.length === 0) return null;

  const act = async (id: string, action: () => Promise<unknown>, tracked = false) => {
    setError(null);
    if (tracked) { setWorking(id); setProgress(null); onBusy(true); onRun?.(id); }
    try { await action(); } catch (e) {
      const appError = toAppError(e);
      // A run the user cancelled is no error to show.
      if (mounted.current && appError.message !== 'cancelled') setError(appError);
    } finally {
      if (tracked) onRun?.(null);
      if (tracked && mounted.current) { setWorking(null); onBusy(false); }
      void reload();
    }
  };
  // The result itself is shown through "Show result", fetched from the app then.
  const approve = (p: AiProposal) => act(p.id, () => approveAiProposal(p.id, next => { if (mounted.current) setProgress(next); }), true);
  // Fetched from the app (it keeps the result, also when this window was closed meanwhile) and checked first; the entry
  // goes only once the window shows the result, and stays when fetching fails.
  const show = (p: AiProposal) => act(p.id, async () => {
    const run: AiRunResult = await openAiResult(p.id);
    const output = toOutput(p.kind, run);
    // An expected error (a registered code), as the backend would report it.
    if (!output) throw Object.assign(new Error('splitterAiProposalGone'), { expected: true });
    onResult(output);
    await dismissAiProposal(p.id);
  });
  const locked = !!disabled || working !== null;
  const waiting = mine.some(p => p.state === 'pending');

  return <section aria-label={t('aiProposalsTitle')} className="space-y-2 rounded-[4px] border border-[var(--line)] p-3">
    <h3 className="m-0 text-body font-semibold">{waiting ? t('aiProposalPending') : t('aiProposalsTitle')}</h3>
    {mine.length === 0 && <p className="m-0 text-small text-[var(--ink-2)]">{t('aiProposalsEmpty')}</p>}
    {mine.map(p => <article key={p.id} className="space-y-2 border-t border-[var(--line)] pt-2 first:border-t-0 first:pt-0">
      <p className="m-0 text-small font-semibold">{t(kindTexts[p.kind])}</p>
      {(p.title || p.rationale) && <div className="space-y-1 text-small">
        <p className="m-0 text-caption text-[var(--ink-2)]">{t('aiProposalAiText')}</p>
        {p.title && <p className="m-0 break-words whitespace-pre-wrap">{p.title}</p>}
        {p.rationale && <p className="m-0 break-words whitespace-pre-wrap text-[var(--ink-2)]">{p.rationale}</p>}
      </div>}
      <p className="m-0 text-caption text-[var(--ink-2)]">{t('aiProposalStep')}</p>
      <pre className="m-0 max-h-40 overflow-auto rounded-[3px] bg-[var(--panel-2,transparent)] p-2 text-caption">{JSON.stringify(p.step, null, 1)}</pre>
      {p.state === 'pending' && <>
        {!p.connected && <p className="m-0 text-small text-[var(--ink-2)]">{t('aiProposalDisconnected')}</p>}
        <div className="flex flex-wrap gap-2">
          <button type="button" className={catalogActionButton} disabled={locked || !p.connected} onClick={() => approve(p)}>{t('aiProposalApprove')}</button>
          <button type="button" className={catalogActionButton} disabled={locked} onClick={() => act(p.id, () => rejectAiProposal(p.id))}>{t('aiProposalReject')}</button>
        </div>
      </>}
      {(p.state === 'approved' || p.state === 'running') && working !== p.id && <p role="status" className="m-0 text-small">{t('aiProposalRunning')}</p>}
      {working === p.id && <OperationStatus busy progress={progress} error={null} />}
      {p.state === 'done' && <>
        <p className="m-0 text-small">{t('aiProposalDone')}</p>
        <div className="flex flex-wrap gap-2">
          <button type="button" className={catalogActionButton} disabled={locked} onClick={() => show(p)}>{t('aiProposalShowResult')}</button>
        </div>
      </>}
      {(p.state === 'failed' || p.state === 'rejected') && <>
        <p className="m-0 text-small">{t(p.state === 'failed' ? 'aiProposalFailed' : 'aiProposalRejected')}</p>
        <button type="button" className={catalogActionButton} disabled={locked} onClick={() => act(p.id, () => dismissAiProposal(p.id))}>{t('aiProposalDismiss')}</button>
      </>}
    </article>)}
    {error && <OperationStatus busy={false} progress={null} error={error} />}
  </section>;
}
