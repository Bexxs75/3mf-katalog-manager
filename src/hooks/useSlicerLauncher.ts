import { useRuntimeEnvironment } from './useRuntimeEnvironment';
import { useCallback, useState } from 'react';
import * as slicerApi from '../lib/api/slicer';
import { toAppError, type AppError } from '../lib/errors';
import type { SlicerConfig } from '../types';

// `openInSlicer` only takes `modelId`/`slicerId`; path and validation live in the backend.
export function useSlicerLauncher(
  slicers: SlicerConfig[],
  primaryId: string | null,
  onNeedsSetup: () => void,
) {
  const { container } = useRuntimeEnvironment();
  const [slicerError, setSlicerError] = useState<AppError | null>(null);
  // A failed start of several files is shown as a notice of its own: the file(s) may not be open anywhere else.
  const [manyError, setManyError] = useState<AppError | null>(null);
  // More files than the backend's confirmation threshold: the question is open, nothing has started yet.
  const [pending, setPending] = useState<{ ids: string[]; slicerId: string; count: number; slicerName: string; oneStart: boolean } | null>(null);

  const openInSlicer = useCallback(
    (modelId: string) => {
      if (container) return;
      if (slicers.length === 0) {
        onNeedsSetup();
        return;
      }
      const target = slicers.find((s) => s.id === primaryId) ?? slicers[0];
      if (!target) {
        onNeedsSetup();
        return;
      }
      setSlicerError(null);
      slicerApi.openInSlicer(modelId, target.id).catch((e) => {
        console.error('[slicer] launch failed:', e);
        setSlicerError(toAppError(e));
      });
    },
    [slicers, primaryId, onNeedsSetup, container],
  );

  const startMany = useCallback((ids: string[], slicerId: string, slicerName: string, confirmed: boolean) => {
    setManyError(null);
    slicerApi.openManyInSlicer(ids, slicerId, confirmed).then((outcome) => {
      if (outcome.needsConfirmation) setPending({ ids, slicerId, count: ids.length, slicerName, oneStart: outcome.oneStart });
    }, (e) => {
      console.error('[slicer] launch failed:', e);
      setManyError(toAppError(e));
    });
  }, []);

  // Above the backend's threshold (more than five files) the backend asks for a confirmation first.
  const openManyInSlicer = useCallback(
    (modelIds: string[]) => {
      if (container || modelIds.length === 0) return;
      if (modelIds.length === 1) {
        openInSlicer(modelIds[0]);
        return;
      }
      const target = slicers.find((s) => s.id === primaryId) ?? slicers[0];
      if (!target) {
        onNeedsSetup();
        return;
      }
      startMany(modelIds, target.id, target.name, false);
    },
    [slicers, primaryId, onNeedsSetup, container, openInSlicer, startMany],
  );

  const confirmMany = useCallback(() => {
    if (!pending) return;
    setPending(null);
    startMany(pending.ids, pending.slicerId, pending.slicerName, true);
  }, [pending, startMany]);
  const cancelMany = useCallback(() => setPending(null), []);
  const dismissManyError = useCallback(() => setManyError(null), []);
  const slicerConfirm = pending ? { count: pending.count, slicerName: pending.slicerName, oneStart: pending.oneStart } : null;

  return { slicerError, openInSlicer, openManyInSlicer, slicerConfirm, confirmMany, cancelMany, manyError, dismissManyError };
}
