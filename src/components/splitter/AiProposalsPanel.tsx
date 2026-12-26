import { useCallback, useEffect, useRef, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { toAppError, type AppError } from '../../lib/errors';
import {
  approveAiProposal, dismissAiProposal, getAiStatus, listAiProposals, onAiChanged, openAiResult, rejectAiProposal,
  type AiProposal, type AiProposalKind, type AiProposalReview, type AiRunResult, type SplitOpResponse, type SplitOpResults, type SplitOutput,
  type SplitProgress,
} from '../../lib/api/splitter';
import type { CutPlane, Vec3 } from '../../lib/splitPlanes';
import { catalogActionButton } from '../CatalogActionDialog';
import { colorSplitResult } from './ColorSplitPanel';
import { fileResult, OperationStatus, type TextKey } from './useSplitOperation';
import { useNumberFormat } from './useFormat';

const kindTexts: Record<AiProposalKind, TextKey> = {
  cut: 'aiProposalKindCut', fit: 'aiProposalKindFit', connectors: 'aiProposalKindConnectors',
  repair: 'aiProposalKindRepair', color_split: 'aiProposalKindColorSplit', paint: 'aiProposalKindPaint', simplify: 'aiProposalKindSimplify',
};

const paintModeTexts: Record<string, TextKey> = { height_range: 'aiPaintModeHeightRange', bucket: 'aiPaintModeBucket', smart: 'aiPaintModeSmart' };

/** The result of an approved proposal as the window shows a tool result; null when it produced no files. */
function toOutput(kind: AiProposalKind, run: AiRunResult): SplitOutput | null {
  const response = { sessionId: run.sessionId, result: run.result, files: run.files, fileInfo: run.fileInfo };
  return kind === 'color_split'
    ? colorSplitResult(response as SplitOpResponse<SplitOpResults['color_split']>)
    : fileResult(response as SplitOpResponse<unknown>);
}

const AXES = { x: 0, y: 1, z: 2 } as const;
const isVec3 = (v: unknown): v is Vec3 => Array.isArray(v) && v.length === 3 && v.every(n => typeof n === 'number' && Number.isFinite(n));

/**
 * The planes of the still open cut proposals in world coordinates, so the preview can draw them like the planes the
 * user sets. Read from what the app resolved (the review), never from the AI's text; anything unusable is left out.
 */
export function proposedPlanes(proposals: AiProposal[]): CutPlane[] {
  const planes: CutPlane[] = [];
  for (const p of proposals) {
    if (p.state !== 'pending' || p.kind !== 'cut') continue;
    for (const step of p.review.steps) {
      if (step.op !== 'cut' || !Array.isArray(step.planes)) continue;
      for (const plane of step.planes as Record<string, unknown>[]) {
        if (plane.kind === 'axis' && typeof plane.axis === 'string' && plane.axis in AXES && typeof plane.offsetMm === 'number' && Number.isFinite(plane.offsetMm)) {
          const k = AXES[plane.axis as keyof typeof AXES];
          const origin: Vec3 = [0, 0, 0];
          const normal: Vec3 = [0, 0, 0];
          origin[k] = plane.offsetMm;
          normal[k] = 1;
          planes.push({ origin, normal });
        } else if (plane.kind === 'free' && isVec3(plane.origin) && isVec3(plane.normal)) {
          planes.push({ origin: plane.origin, normal: plane.normal });
        }
      }
    }
  }
  return planes;
}

/** The names the AI gives a chain step: structure of its own, no value the app determined. */
const CHAIN_KEYS = new Set(['id', 'after']);

/** A step's values as rows (`planes › 1 › offsetMm: 5`); only numbers and fixed names come from the app. */
function stepRows(value: unknown, num: (n: number, digits: number) => string, path: string[] = []): [string, string][] {
  if (Array.isArray(value)) return value.flatMap((v, i) => stepRows(v, num, [...path, String(i + 1)]));
  if (value && typeof value === 'object') return Object.entries(value).filter(([k]) => path.length > 0 || !CHAIN_KEYS.has(k)).flatMap(([k, v]) => stepRows(v, num, [...path, k]));
  // Whole numbers stay as they are: they are ids and counts, which must not get thousands separators.
  return [[path.join(' › '), typeof value === 'number' && !Number.isInteger(value) ? num(value, 3) : String(value)]];
}

const HEX_COLOR = /^#[0-9a-f]{6}$/i;

/** The filament colours a paint step sets (slot number and `#RRGGBB`), as far as they are well-formed. */
const paintFilaments = (filaments: unknown): { filament: number; color: string }[] => (Array.isArray(filaments) ? filaments : [])
  .filter((f): f is { filament: number; color: string } => !!f && typeof f === 'object' && Number.isInteger((f as { filament?: unknown }).filament)
    && typeof (f as { color?: unknown }).color === 'string' && HEX_COLOR.test((f as { color: string }).color));

/** The distinct modes of a paint step's strokes, in the order they first appear. */
const paintModes = (strokes: unknown[]): string[] => [...new Set(strokes.map(stroke => (stroke && typeof stroke === 'object' ? String((stroke as { mode?: unknown }).mode) : '?')))];

/**
 * What the run will do, as the app resolved it (printer from the catalog, every step, the objects): shown apart from
 * the AI's words, and approving binds to exactly this state.
 */
function ProposalReview({ review, waiting = false }: { review: AiProposalReview; waiting?: boolean }) {
  const t = useT();
  const num = useNumberFormat();
  const mm = (value: number) => num(value, 1);
  const printer = review.printer;
  return <div className="space-y-1 rounded-[3px] border border-[var(--line)] p-2 text-small" data-testid="ai-proposal-review">
    <p className="m-0 text-caption font-semibold">{t('aiProposalAppChecked')}</p>
    <dl className="m-0 grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5">
      <dt className="text-[var(--ink-2)]">{t('aiProposalModel')}</dt>
      <dd className="m-0 break-words">{review.modelName ?? '–'}</dd>
      <dt className="text-[var(--ink-2)]">{t('aiProposalPrinter')}</dt>
      <dd className="m-0 break-words">
        {printer ? <>
          <span className="block">{printer.name}</span>
          <span className="block">{printer.bedShape === 'circle'
            ? t('aiProposalBedCircle').replace('{d}', mm(printer.bedDiameterMm ?? 0))
            : t('aiProposalBedRect').replace('{w}', mm(printer.bedWidthMm ?? 0)).replace('{d}', mm(printer.bedDepthMm ?? 0))}</span>
          <span className="block">{t('aiProposalPrinterLimits').replace('{h}', mm(printer.heightMm)).replace('{m}', mm(printer.marginMm))
            .replace('{k}', String(printer.keepOuts))}</span>
        </> : review.printerMissing ? <span role="alert">{t('aiProposalPrinterMissing')}</span> : t('aiProposalPrinterNone')}
      </dd>
      <dt className="text-[var(--ink-2)]">{t('aiProposalObjects')}</dt>
      <dd className="m-0">{review.objects.length ? review.objects.join(', ') : t('aiProposalObjectsAll')}</dd>
    </dl>
    {review.steps.map((step, i) => step.op === 'paint' && Array.isArray(step.strokes) ? <p key={`paint-${i}`} className="m-0">{
      t('aiProposalPaintSummary').replace('{n}', String(step.strokes.length)).replace('{modes}', paintModes(step.strokes).map(m => paintModeTexts[m] ? t(paintModeTexts[m]) : m).join(', '))
    }</p> : null)}
    {review.steps.map((step, i) => {
      const colours = step.op === 'paint' ? paintFilaments(step.filaments) : [];
      return colours.length ? <p key={`filaments-${i}`} className="m-0" data-testid="ai-paint-filaments">
        {t('aiProposalPaintFilaments').replace('{list}', colours.map(c => `${c.filament}: ${c.color}`).join(', '))}
        {colours.map(c => <span key={c.filament} aria-hidden className="ml-1 inline-block h-3 w-3 rounded-[2px] border border-[var(--line)] align-middle" style={{ backgroundColor: c.color }} />)}
      </p> : null;
    })}
    {/* A waiting connectors step has no result to lay out yet: its parts are not known before the cut ran. */}
    {!waiting && review.steps.some(s => s.op === 'connectors') && <p className="m-0">{review.runParts === null
      ? t('aiProposalRunGone') : t('aiProposalRunParts').replace('{n}', String(review.runParts))}</p>}
    <p className="m-0 text-caption text-[var(--ink-2)]">{t('aiProposalStep')}</p>
    {review.steps.map((step, i) => <dl key={i} className="m-0 grid max-h-40 grid-cols-[auto_1fr] gap-x-3 overflow-auto text-caption">
      {stepRows(step, num).map(([key, value]) => <div key={key} className="contents">
        <dt className="text-[var(--ink-2)]">{key}</dt><dd className="m-0 break-words">{value}</dd>
      </div>)}
    </dl>)}
  </div>;
}

/**
 * What a connected AI program proposes for the open model. Nothing runs before the user approves it
 * here; the AI's own words are shown as plain text and marked as such.
 */
export function AiProposalsPanel({ fileId, disabled, onBusy, onRun, onResult, onPlanes }: {
  fileId: string;
  disabled?: boolean;
  onBusy: (busy: boolean) => void;
  /** The proposal whose approved run is going on now (null when none), so the window's cancel reaches it. */
  onRun?: (proposalId: string | null) => void;
  onResult: (result: SplitOutput) => void;
  /** The planes of this model's open cut proposals (empty when none), for the preview. */
  onPlanes?: (planes: CutPlane[]) => void;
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
  const planesKey = JSON.stringify(proposedPlanes(mine));
  const onPlanesRef = useRef(onPlanes);
  onPlanesRef.current = onPlanes;
  // The preview shows a plane only while its proposal is open: rejecting, withdrawing and approving all empty the list.
  useEffect(() => { onPlanesRef.current?.(JSON.parse(planesKey) as CutPlane[]); }, [planesKey]);
  useEffect(() => () => onPlanesRef.current?.([]), []);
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
  // Bound to the review shown: when it changed meanwhile, the app refuses and the list shows the new state.
  const approve = (p: AiProposal) => act(p.id, () => approveAiProposal(p.id, p.review.digest, next => { if (mounted.current) setProgress(next); }), true);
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
  const anyPending = mine.some(p => p.state === 'pending');
  // Chain steps are numbered by their place in this list; a step in a chain says which one it waits for.
  const inChain = new Set(mine.flatMap(p => p.after ? [p.id, p.after] : []));
  const numberOf = (id: string | null) => { const at = id ? mine.findIndex(p => p.id === id) : -1; return at < 0 ? null : at + 1; };

  return <section aria-label={t('aiProposalsTitle')} className="space-y-2 rounded-[4px] border border-[var(--line)] p-3">
    <h3 className="m-0 text-body font-semibold">{anyPending ? t('aiProposalPending') : t('aiProposalsTitle')}</h3>
    {mine.length === 0 && <p className="m-0 text-small text-[var(--ink-2)]">{t('aiProposalsEmpty')}</p>}
    {mine.map((p, index) => {
      // A rejected step that waited for another one was discarded with it: shown struck through.
      const struck = p.state === 'rejected' && p.after !== null;
      return <article key={p.id} data-struck={struck ? 'true' : undefined} className={`space-y-2 border-t border-[var(--line)] pt-2 first:border-t-0 first:pt-0 ${struck ? 'line-through opacity-70' : ''}`}>
      <p className="m-0 text-small font-semibold">{inChain.has(p.id) && <span className="font-normal text-[var(--ink-2)]">{t('aiProposalStepNumber').replace('{n}', String(index + 1))}: </span>}{t(kindTexts[p.kind])}</p>
      {(p.title || p.rationale) && <div className="space-y-1 text-small">
        <p className="m-0 text-caption text-[var(--ink-2)]">{t('aiProposalAiText')}</p>
        {p.title && <p className="m-0 break-words whitespace-pre-wrap">{p.title}</p>}
        {p.rationale && <p className="m-0 break-words whitespace-pre-wrap text-[var(--ink-2)]">{p.rationale}</p>}
      </div>}
      <ProposalReview review={p.review} waiting={p.state === 'waiting'} />
      {p.state === 'waiting' && <p role="status" className="m-0 text-small text-[var(--ink-2)]">{t('aiProposalWaitingFor').replace('{n}', String(numberOf(p.after) ?? '?'))}</p>}
      {p.state === 'pending' && <>
        {!p.connected && <p className="m-0 text-small text-[var(--ink-2)]">{t('aiProposalDisconnected')}</p>}
        <div className="flex flex-wrap gap-2">
          <button type="button" className={catalogActionButton} disabled={locked || !p.connected || p.review.printerMissing} onClick={() => approve(p)}>{t('aiProposalApprove')}</button>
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
        <p className="m-0 text-small">{t(p.failure === 'no_run' ? 'aiProposalNoCutFaces' : p.state === 'failed' || (p.failure && !p.failure.startsWith('predecessor_')) ? 'aiProposalFailed' : p.failure ? 'aiProposalPredecessorGone' : 'aiProposalRejected')}</p>
        <button type="button" className={catalogActionButton} disabled={locked} onClick={() => act(p.id, () => dismissAiProposal(p.id))}>{t('aiProposalDismiss')}</button>
      </>}
    </article>;
    })}
    {error && <OperationStatus busy={false} progress={null} error={error} />}
  </section>;
}
