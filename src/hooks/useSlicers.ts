import { uiSettings } from '../lib/uiSettings';
import { useRuntimeEnvironment } from './useRuntimeEnvironment';
import { useSettingsChanged, useUiSettingsRefresh } from './useSettingsSync';
import { useCallback, useEffect, useState } from 'react';
import * as catalogMetaApi from '../lib/api/catalogMeta';
import * as slicerApi from '../lib/api/slicer';
import { toAppError, type AppError } from '../lib/errors';
import type { SlicerDto } from '../lib/api/slicer';
import type { SlicerConfig } from '../types';

const PRIMARY_ID_STORAGE_KEY = '3mf-katalog-primary-slicer-id';
const HIDDEN_IDS_STORAGE_KEY = '3mf-katalog-hidden-slicer-ids';

function toSlicerConfig(dto: SlicerDto): SlicerConfig {
  return { id: dto.id, name: dto.name, path: dto.executablePath };
}

function loadHiddenIds(): Set<string> {
  try {
    const raw = uiSettings.getItem(HIDDEN_IDS_STORAGE_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return new Set(Array.isArray(parsed) ? parsed : []);
  } catch {
    return new Set();
  }
}

/**
 * Slicer programs from the backend registry. Only the primary slicer and a
 * "hidden" list stay local: there is no command to delete from the
 * registry, "Remove" only hides.
 */
export function useSlicers() {
  const { container } = useRuntimeEnvironment();
  const [slicers, setSlicers] = useState<SlicerConfig[]>([]);
  const [primaryId, setPrimaryIdState] = useState<string | null>(
    () => uiSettings.getItem(PRIMARY_ID_STORAGE_KEY),
  );
  const [hiddenIds, setHiddenIds] = useState<Set<string>>(loadHiddenIds);
  const [addSlicerError, setAddSlicerError] = useState<AppError | null>(null);

  const applyRegistry = useCallback((rows: SlicerDto[]) => {
    // One entry per id: registering an already known program returns the existing
    // entry, which must never show up a second time in the list.
    const seen = new Set<string>();
    setSlicers(rows.filter((r) => !seen.has(r.id) && seen.add(r.id)).map(toSlicerConfig));
  }, []);

  useEffect(() => {
    if (import.meta.env.VITE_TARGET === 'web' || container) return;
    catalogMetaApi.scanInstalledSlicers()
      .then(applyRegistry)
      .catch((e) => {
        // Convenience feature: a failure is only logged.
        console.warn('[slicer-scan] automatic slicer detection failed:', e);
      });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [container]);

  // The settings window adds slicers (backend registry) and picks the primary one or hides one (stored preferences).
  useUiSettingsRefresh(() => uiSettings.getItem(PRIMARY_ID_STORAGE_KEY), setPrimaryIdState);
  useUiSettingsRefresh(() => uiSettings.getItem(HIDDEN_IDS_STORAGE_KEY), () => setHiddenIds(loadHiddenIds()));
  useSettingsChanged(change => {
    if (import.meta.env.VITE_TARGET === 'web' || container || change.kind !== 'backend' || change.command !== 'pick_and_register_slicer') return;
    slicerApi.listRegisteredSlicers().then(applyRegistry)
      .catch((e) => console.warn('[slicer-scan] reading the registry again failed:', e));
  });

  const addSlicer = useCallback(async () => {
    if (import.meta.env.VITE_TARGET === 'web' || container) return null;
    // The file dialog runs in the backend, the frontend passes no path through.
    // Failure is realistic (validate_slicer_path rejects; an already registered
    // program is not a failure but returns the existing entry), hence the display via addSlicerError.
    try {
      setAddSlicerError(null);
      const picked = await slicerApi.pickAndRegisterSlicer();
      if (!picked) return null;
      const rows = await slicerApi.listRegisteredSlicers();
      applyRegistry(rows);
      // The user may have hidden this slicer earlier; choosing it again means they
      // want it back, otherwise the action would look like it did nothing.
      setHiddenIds((prev) => {
        if (!prev.has(picked.id)) return prev;
        const next = new Set(prev);
        next.delete(picked.id);
        uiSettings.setItem(HIDDEN_IDS_STORAGE_KEY, JSON.stringify([...next]));
        return next;
      });
      setPrimaryIdState((prev) => {
        if (prev) return prev;
        uiSettings.setItem(PRIMARY_ID_STORAGE_KEY, picked.id);
        return picked.id;
      });
      return picked;
    } catch (e) {
      console.error('[slicer-register] registration failed:', e);
      setAddSlicerError(toAppError(e));
      return null;
    }
  }, [applyRegistry, container]);

  const removeSlicer = useCallback((id: string) => {
    setHiddenIds((prev) => {
      const next = new Set(prev);
      next.add(id);
      uiSettings.setItem(HIDDEN_IDS_STORAGE_KEY, JSON.stringify([...next]));
      return next;
    });
    setPrimaryIdState((prev) => {
      if (prev !== id) return prev;
      uiSettings.removeItem(PRIMARY_ID_STORAGE_KEY);
      return null;
    });
  }, []);

  const setPrimary = useCallback((id: string) => {
    uiSettings.setItem(PRIMARY_ID_STORAGE_KEY, id);
    setPrimaryIdState(id);
  }, []);

  const visibleSlicers = slicers.filter((s) => !hiddenIds.has(s.id));

  return {
    slicers: container ? [] : visibleSlicers,
    primaryId,
    addSlicer,
    addSlicerError,
    removeSlicer,
    setPrimary,
  };
}
