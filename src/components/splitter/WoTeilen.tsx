import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { useFormatCount, useT } from '../../i18n/LanguageContext';
import { describeSplitModel, type DescribeAxis, type DescribeModelResult, type DescribeObject } from '../../lib/api/splitter';
import { toAppError, type AppError } from '../../lib/errors';
import type { PlaneSpec } from '../../lib/splitPlanes';
import { MAX_SUGGESTED_PLANES, partCount, planeCount, planeSpecs, summarize, type AxisSuggestion, type WhereSummary } from '../../lib/whereToSplit';
import { loadWhereOpen, saveWhereOpen } from '../../lib/whereToSplitPreference';
import { catalogActionBase } from '../CatalogActionDialog';
import { Icon } from '../Icon';
import { useNumberFormat } from './useFormat';
import { SplitErrorText } from './useSplitOperation';

/** The printer the model is checked against: the one picked in the splitter, or none without a usable one. */
export interface WhereTarget { id: string; name: string }

type State =
  | { status: 'loading' }
  | { status: 'ready'; result: DescribeModelResult }
  | { status: 'failed'; error: AppError }
  | { status: 'unavailable' };

interface Props {
  fileId: string;
  /** Null: no printer with bed dimensions, the model is measured without a fit check. */
  printer: WhereTarget | null;
  /** The chosen figures (undefined: all); the one answer is narrowed to them without asking again. */
  scope: number[] | undefined;
  /** Planes are being cut or saved: they cannot be taken over now. */
  disabled?: boolean;
  /** The ticked planes, to draw them in the preview until they are taken over; null for none. */
  onPreview?: (planes: PlaneSpec[] | null) => void;
  onApply: (planes: PlaneSpec[]) => void;
  /** Ids of the planes the plane tool holds now; once they differ from the taken-over ones (undo, edit), "taken over" no longer stands. */
  currentPlaneIds?: string[];
}

const focus = 'focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]';
const applyButton = `${catalogActionBase} border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink,white)] hover:brightness-110 disabled:opacity-40 disabled:cursor-default ${focus}`;
const plainButton = `${catalogActionBase} border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] hover:border-[var(--accent)] ${focus}`;
const AXIS_KEY = { x: 'splitWhereAxisX', y: 'splitWhereAxisY', z: 'splitWhereAxisZ' } as const;

function Status({ ok, children }: { ok: boolean; children: React.ReactNode }) {
  return (
    <p className={`m-0 flex items-start gap-2 text-small font-semibold ${ok ? 'text-[var(--good)]' : 'text-[var(--warn)]'}`}>
      <span className="mt-0.5 flex-none"><Icon name={ok ? 'check' : 'warning'} size={16} /></span>
      <span className="text-[var(--ink)]">{children}</span>
    </p>
  );
}

/**
 * "Where to split?": measures the model (the engine's read-only `describe_model`, computed from the
 * sizes alone) and says whether it fits the printer's bed. If not, it suggests planes per axis,
 * which the user ticks and takes over into the straight-cut tool; nothing is split before "Split".
 */
export function WoTeilen({ fileId, printer, scope, disabled, onPreview, onApply, currentPlaneIds }: Props) {
  const t = useT();
  const count = useFormatCount();
  const id = useId();
  const [state, setState] = useState<State>({ status: 'loading' });
  const [attempt, setAttempt] = useState(0);
  const [unticked, setUnticked] = useState<ReadonlySet<DescribeAxis>>(new Set());
  const [appliedKey, setAppliedKey] = useState<string | null>(null);
  const [choice, setChoice] = useState<boolean | null>(loadWhereOpen);
  const printerId = printer?.id ?? null;

  useEffect(() => {
    // A late answer for an earlier file or printer is dropped.
    let current = true;
    setState({ status: 'loading' });
    describeSplitModel(fileId, printerId).then(
      result => { if (current) setState(result ? { status: 'ready', result } : { status: 'unavailable' }); },
      (error: unknown) => {
        if (!current) return;
        const failure = toAppError(error);
        setState(failure.message === 'addonUnavailable' ? { status: 'unavailable' } : { status: 'failed', error: failure });
      },
    );
    return () => { current = false; };
  }, [fileId, printerId, attempt]);

  const scopeKey = scope?.join(',') ?? 'all';
  const summary: WhereSummary | null = useMemo(() => (state.status === 'ready' ? summarize(state.result, scope) : null), [state, scopeKey]);
  // A new answer or other figures start from "every axis ticked" and "not taken over".
  useEffect(() => { setUnticked(new Set()); setAppliedKey(null); }, [state, scopeKey]);

  const fits = !summary?.fit || summary.fit.fitsAsIs;
  const ticked: AxisSuggestion[] = summary && !fits ? summary.axes.filter(a => !unticked.has(a.axis)) : [];
  const specs = useMemo(() => planeSpecs(ticked), [summary, unticked, fits]);
  const specKey = specs.map(s => s.id).join('|');
  const stillInTool = currentPlaneIds === undefined || currentPlaneIds.join('|') === specKey;
  const applied = appliedKey !== null && appliedKey === specKey && stillInTool;
  const tooMany = specs.length > MAX_SUGGESTED_PLANES;

  // Without a choice of its own the panel is open when the model does not fit or measuring failed (the retry is in it), and one line otherwise.
  const open = choice ?? ((!!summary && !fits) || state.status === 'failed');
  const toggle = () => { saveWhereOpen(!open); setChoice(!open); };

  const previewRef = useRef(onPreview);
  previewRef.current = onPreview;
  // The suggestion is drawn only while the card is being looked at: otherwise the preview shows what "Split" cuts.
  const [looking, setLooking] = useState(false);
  useEffect(() => { previewRef.current?.(looking && open && !applied && specs.length > 0 && !tooMany ? specs : null); }, [looking, open, specKey, applied, tooMany]);
  useEffect(() => () => previewRef.current?.(null), []);

  const cuts = summary ? planeCount(summary.axes) : 0;
  let line: string;
  let icon: 'check' | 'warning' | 'info' = 'info';
  let tone = 'text-[var(--ink-2)]';
  if (state.status === 'loading') line = t('splitWhereLoading');
  else if (state.status === 'unavailable') line = t('splitWhereUnavailable');
  else if (state.status === 'failed') { line = t('splitWhereFailed'); icon = 'warning'; tone = 'text-[var(--crit)]'; }
  else if (!summary?.fit) line = t('splitWhereNoPrinter');
  else if (fits) { line = t('splitWhereFits'); icon = 'check'; tone = 'text-[var(--good)]'; }
  else { line = cuts ? count(t('splitWhereNoFitCuts'), cuts) : t('splitWhereNoFit'); icon = 'warning'; tone = 'text-[var(--warn)]'; }

  return (
    <section aria-label={t('splitWhereTitle')} className="rounded-[4px] border border-[var(--line)] bg-[var(--panel-2)]"
      onPointerEnter={() => setLooking(true)} onPointerLeave={() => setLooking(false)} onFocus={() => setLooking(true)}
      onBlur={e => { if (!e.currentTarget.contains(e.relatedTarget)) setLooking(false); }}>
      <button type="button" aria-expanded={open} aria-controls={`${id}-panel`} onClick={toggle}
        className={`w-full min-h-9 px-2 flex items-center gap-2 bg-transparent border-0 text-left cursor-pointer text-small text-[var(--ink)] ${focus}`}>
        <span aria-hidden="true" className={`inline-flex flex-none ${tone}`}><Icon name={icon} size={16} /></span>
        <span className="font-semibold">{t('splitWhereTitle')}</span>
        <span className="flex-1 min-w-0 truncate text-[var(--ink-2)]">{line}</span>
        <span aria-hidden="true" className={`inline-flex flex-none text-[var(--ink-2)] transition-transform ${open ? '' : '-rotate-90'}`}><Icon name="chevron" size={14} /></span>
      </button>
      {/* The line above may be cut off in a narrow sidebar and a closed panel hides its content: the result is announced here. */}
      <span role="status" className="sr-only">{state.status === 'loading' ? '' : line}</span>
      <div id={`${id}-panel`} hidden={!open} className="px-3 pb-3 pt-2 border-t border-[var(--line)]">
        {state.status === 'loading' && (
          <div className="space-y-2">
            <p className="m-0 text-small text-[var(--ink-2)]">{t('splitWhereLoadingText')}</p>
            <div aria-hidden="true" className="space-y-1.5">
              <div className="h-3 w-3/4 rounded bg-[var(--line)] animate-pulse motion-reduce:animate-none" />
              <div className="h-3 w-1/2 rounded bg-[var(--line)] animate-pulse motion-reduce:animate-none" />
            </div>
          </div>
        )}
        {state.status === 'unavailable' && (
          <div role="note" className="space-y-1">
            <p className="m-0 text-small font-semibold">{t('splitWhereUnavailableTitle')}</p>
            <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitWhereUnavailableText')}</p>
          </div>
        )}
        {state.status === 'failed' && (
          <div className="space-y-2">
            <p className="m-0 text-small font-semibold text-[var(--crit)]">{t('splitWhereFailedTitle')}</p>
            <p role="alert" className="m-0 text-caption text-[var(--ink-2)] break-words"><SplitErrorText error={state.error} /></p>
            <button type="button" className={plainButton} onClick={() => setAttempt(n => n + 1)}>{t('splitWhereRetry')}</button>
            <p className="m-0 text-caption text-[var(--ink-3)]">{t('splitWhereFailedHint')}</p>
          </div>
        )}
        {summary && (
          <div className="space-y-3">
            <Facts summary={summary} />
            {summary.incomplete && <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitWhereIncomplete')}</p>}
            {summary.fit ? <FitText summary={summary} printer={printer} notes={state.status === 'ready' ? fitNotes(state.result.objects, scope) : NO_NOTES} /> : <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitWhereNoPrinterText')}</p>}
            {!fits && summary.axes.length > 0 && (
              <Suggestions axes={summary.axes} unticked={unticked} onUnticked={setUnticked} specs={specs} figures={summary.figures}
                applied={applied} tooMany={tooMany} disabled={!!disabled} onApply={() => { setAppliedKey(specKey); onApply(specs); }} />
            )}
          </div>
        )}
      </div>
    </section>
  );
}

function Facts({ summary }: { summary: WhereSummary }) {
  const t = useT();
  const num = useNumberFormat();
  const dims = summary.sizeMm.map(v => num(v, 1)).join(' × ');
  return (
    <dl className="m-0 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-small">
      <dt className="text-[var(--ink-2)]">{t('splitWhereSize')}</dt><dd className="m-0 tabular-nums">{dims} mm</dd>
      <dt className="text-[var(--ink-2)]">{t('splitWhereBodies')}</dt>
      <dd className="m-0 tabular-nums">{num(summary.bodies)} · {t(summary.watertight ? 'splitWhereWatertight' : 'splitWhereNotWatertight')}</dd>
      <dt className="text-[var(--ink-2)]">{t('splitWhereTriangles')}</dt><dd className="m-0 tabular-nums">{num(summary.triangles)}</dd>
      {summary.filaments.length > 0 && <>
        <dt className="text-[var(--ink-2)]">{t('splitWhereFilaments')}</dt>
        <dd className="m-0 flex flex-wrap gap-x-3 gap-y-0.5">
          {summary.filaments.map(f => (
            <span key={f.filament} className="inline-flex items-center gap-1">
              <span aria-hidden="true" className="inline-block w-3 h-3 rounded-sm border border-[var(--line-strong)]" style={f.color ? { background: f.color } : undefined} />
              {f.name || `#${f.filament}`}
            </span>
          ))}
        </dd>
      </>}
    </dl>
  );
}

export interface FitNotes { turnedUp?: DescribeAxis; several: boolean }
const NO_NOTES: FitNotes = { several: false };

/** Hints for "fits as is": the check runs per object, so a lying object or several objects make the plain "fits" misleading. */
export function fitNotes(objects: readonly DescribeObject[], scope: readonly number[] | undefined): FitNotes {
  const mine = objects.filter(o => !scope || scope.includes(o.objectId));
  // Older engines only report the best orientation, so keep using it as a fallback.
  const turned = mine.find(o => o.fit?.fits && !o.fit.fitsUpright && o.fit.bestUp && o.fit.bestUp !== 'z');
  return { turnedUp: turned?.fit?.bestUp, several: mine.length > 1 };
}

function FitText({ summary, printer, notes }: { summary: WhereSummary; printer: WhereTarget | null; notes: FitNotes }) {
  const t = useT();
  const num = useNumberFormat();
  const fit = summary.fit!;
  const name = printer?.name ?? '';
  if (fit.fitsAsIs) {
    return (
      <div className="space-y-1">
        <Status ok>{t('splitWhereFitsText').replace('{0}', name)}</Status>
        {notes.turnedUp && <p className="m-0 pl-6 text-caption text-[var(--ink-2)]">{t('splitWhereFitsTurned').replace('{0}', notes.turnedUp.toUpperCase())}</p>}
        {notes.several && <p className="m-0 pl-6 text-caption text-[var(--ink-2)]">{t('splitWhereFitsEach')}</p>}
      </div>
    );
  }
  const usable = fit.usableMm.map(v => num(v, 1)).join(' × ');
  const missing = num(fit.missingMm, 1);
  const text = fit.bestUp === 'z' ? t('splitWhereMissingUpright')
    : fit.bestUp ? t('splitWhereMissingTurned').replace('{2}', fit.bestUp.toUpperCase())
      : t('splitWhereMissing');
  return (
    <div className="space-y-1">
      <Status ok={false}>{t('splitWhereNoFitText').replace('{0}', name)}</Status>
      <p className="m-0 pl-6 text-caption text-[var(--ink-2)]">{text.replace('{0}', missing).replace('{1}', usable)}</p>
    </div>
  );
}

interface SuggestionsProps {
  axes: AxisSuggestion[]; unticked: ReadonlySet<DescribeAxis>; onUnticked: (next: ReadonlySet<DescribeAxis>) => void;
  specs: PlaneSpec[]; figures: number; applied: boolean; tooMany: boolean; disabled: boolean; onApply: () => void;
}

function Suggestions({ axes, unticked, onUnticked, specs, figures, applied, tooMany, disabled, onApply }: SuggestionsProps) {
  const t = useT();
  const count = useFormatCount();
  const num = useNumberFormat();
  const id = useId();
  const ticked = axes.filter(a => !unticked.has(a.axis));
  const flip = (axis: DescribeAxis) => { const next = new Set(unticked); if (!next.delete(axis)) next.add(axis); onUnticked(next); };
  return (
    <div className="space-y-2">
      <p id={`${id}-title`} className="m-0 text-small font-semibold">{t('splitWhereSuggest')}</p>
      <ul aria-labelledby={`${id}-title`} className="m-0 p-0 list-none space-y-1">
        {axes.map(a => {
          const on = !unticked.has(a.axis);
          return (
            <li key={a.axis}>
              <label className={`flex items-start gap-2 rounded-[3px] border px-2 py-1.5 text-small cursor-pointer ${on ? 'border-[var(--accent)] bg-[var(--accent-soft)]' : 'border-[var(--line)] bg-[var(--panel)]'}`}>
                <input type="checkbox" className="mt-1 w-4 h-4 shrink-0 accent-[var(--accent)]" checked={on} onChange={() => flip(a.axis)} />
                <span>
                  <span className="block font-semibold">
                    {count(t('splitWhereAxisLine'), a.positions.length).replace('{axis}', t(AXIS_KEY[a.axis])).replace('{at}', a.positions.map(p => num(p, 1)).join(' / '))}
                  </span>
                  <span className="block text-caption text-[var(--ink-2)]">{t('splitWhereAxisDetail').replace('{0}', num(a.extentMm, 1)).replace('{1}', num(a.limitMm, 1))}</span>
                  {!a.complete && <span className="block text-caption text-[var(--ink-2)]">{t('splitWhereAxisIncomplete')}</span>}
                </span>
              </label>
            </li>
          );
        })}
      </ul>
      <p className="m-0 text-caption text-[var(--ink-2)]" aria-live="polite">
        {!specs.length ? t('splitWhereNothing')
          : tooMany ? t('splitWhereTooMany').replace('{0}', String(MAX_SUGGESTED_PLANES))
            : (figures === 1 ? t('splitWhereParts').replace('{0}', num(partCount(ticked))) : t('splitWherePlanes').replace('{0}', num(specs.length)))}
      </p>
      {applied
        ? (
          <p role="status" className="m-0 flex items-start gap-2 text-small font-semibold">
            <span aria-hidden="true" className="mt-0.5 flex-none text-[var(--good)]"><Icon name="check" size={16} /></span>
            <span>{count(t('splitWhereApplied'), specs.length)}</span>
          </p>
        )
        : <button type="button" className={`${applyButton} w-full h-9`} disabled={disabled || !specs.length || tooMany} onClick={onApply}>{t('splitWhereApply').replace('{0}', String(specs.length))}</button>}
      <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitWhereNote')}</p>
    </div>
  );
}
