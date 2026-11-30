import { useContext, useEffect, useRef, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import type { Translations } from '../../i18n/types';
import { ErrorText } from '../../diagnostics/ErrorText';
import { toAppError, type AppError } from '../../lib/errors';
import { discardSplit, runSplitOp, type FileSplitResult, type SplitOp, type SplitOpArgs, type SplitOpResponse, type SplitOpResults, type SplitProgress } from '../../lib/api/splitter';
import errorKeys from '../../lib/splitterErrorKeys.json';
import { FigureScopeContext } from './FigureScope';

export type TextKey = { [K in keyof Translations]: Translations[K] extends string ? K : never }[keyof Translations];
export interface ToolProps { fileId: string; onResult: (result: FileSplitResult) => void; onBusy: (busy: boolean) => void }

// Texts for reasons the engine names in its detail; the app maps those to these keys.
const detailKeys = ['splitterErrRimFaceTooSmall', 'splitterErrRimDepth', 'splitterErrConnectorFaceTooSmall', 'splitterErrConnectorCollision', 'splitterErrConnectorPlacement', 'splitterErrColorPartition', 'splitterErrColorMeshOpen', 'splitterErrNegativeVolume', 'splitterErrPaintStrokes', 'splitterErrPaintTooFine', 'splitterErrColorLayersTooSmall', 'splitterErrColorLayerTooMany'];

export function SplitErrorText({ error }: { error: AppError }) {
  const t = useT();
  const key = error.message === 'splitterFailed' ? error.params?.[0] : undefined;
  return key && (errorKeys.includes(key) || detailKeys.includes(key)) ? <span>{t(key as TextKey)}</span> : <ErrorText error={error} />;
}

export function useSplitOperation(fileId: string, onBusy: (busy: boolean) => void) {
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<SplitProgress | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const active = useRef(false);
  const mounted = useRef(true);
  const figures = useContext(FigureScopeContext);
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; }; }, []);
  async function run<O extends SplitOp>(op: O, args: SplitOpArgs[O]): Promise<SplitOpResponse<SplitOpResults[O]> | undefined> {
    if (active.current) return;
    active.current = true;
    setBusy(true); setProgress(null); setError(null); onBusy(true);
    try {
      // Only with a choice of figures: older calls (and their tests) keep their four arguments.
      const scope: [number[]] | [] = figures ? [figures] : [];
      const response = await runSplitOp(fileId, op, args, p => { if (mounted.current) setProgress(p); }, ...scope);
      if (!mounted.current) {
        if (response.sessionId) void discardSplit(response.sessionId).catch(() => {});
        return;
      }
      return response;
    } catch (e) {
      const appError = toAppError(e);
      if (mounted.current && appError.message !== 'cancelled') setError(appError);
    } finally {
      active.current = false;
      if (mounted.current) { setBusy(false); onBusy(false); }
    }
  }
  return { run, busy, progress, error };
}

export function OperationStatus({ busy, progress, error }: { busy: boolean; progress: SplitProgress | null; error: AppError | null }) {
  const t = useT();
  const percent = progress?.total ? Math.max(0, Math.min(100, Math.round(progress.done / progress.total * 100))) : undefined;
  return <>
    {busy && <div role="status" className="space-y-1 text-small"><p>{t('splitRunning')}{percent !== undefined && ` · ${percent} %`}</p>
      <progress className="w-full" max={100} value={percent} aria-label={t('splitProgressLabel')} /></div>}
    {error && <p role="alert" className="text-small text-[var(--crit)] break-words"><SplitErrorText error={error} /></p>}
  </>;
}

export function fileResult(response: SplitOpResponse<unknown>): FileSplitResult | null {
  return response.sessionId && response.files.length ? { sessionId: response.sessionId, files: response.files, fileInfo: response.fileInfo, connectorParts: [] } : null;
}
