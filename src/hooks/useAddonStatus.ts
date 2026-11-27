import { useCallback, useEffect, useSyncExternalStore } from 'react';
import { getAddonStatus, UNAVAILABLE_ADDON_STATUS, type AddonStatus } from '../lib/api/addons';
import { toAppError, type AppError } from '../lib/errors';
import { useRuntimeEnvironment } from './useRuntimeEnvironment';

interface Snapshot {
  status: AddonStatus | null;
  loading: boolean;
  error: AppError | null;
}

// One shared copy so the settings entry, the context menu and the dialog never disagree after an install.
let snapshot: Snapshot = { status: null, loading: false, error: null };
const listeners = new Set<() => void>();
let inFlight: Promise<void> | null = null;

function publish(next: Snapshot) {
  snapshot = next;
  listeners.forEach(listener => listener());
}

/** Replaces the shared status, e.g. with the answer of an install or remove. */
export function publishAddonStatus(status: AddonStatus) {
  publish({ ...snapshot, status, loading: false, error: null });
}

/** Reads the status from the backend (local files only). Concurrent calls share one request. */
export function refreshAddonStatus(): Promise<void> {
  if (inFlight) return inFlight;
  publish({ ...snapshot, loading: true });
  // An answer that is not a status object counts as "unavailable": an empty status would be asked for again on every render.
  inFlight = Promise.resolve().then(() => getAddonStatus()).then(
    answer => publish({ ...snapshot, status: answer && typeof answer === 'object' ? answer : UNAVAILABLE_ADDON_STATUS, loading: false, error: null }),
    error => publish({ ...snapshot, loading: false, error: toAppError(error) }),
  ).finally(() => { inFlight = null; });
  return inFlight;
}

/** Test helper: forgets everything the module cached. */
export function resetAddonStatusForTests() {
  snapshot = { status: null, loading: false, error: null };
  inFlight = null;
  listeners.clear();
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
};
const read = () => snapshot;

/**
 * Status of the optional add-on packages. Nothing is asked at app start: the first component that uses this
 * hook triggers the read. In the web build and in a container there is no add-on support, so the backend is
 * never asked and the status is a fixed "unavailable".
 */
export function useAddonStatus() {
  const { container } = useRuntimeEnvironment();
  const supported = import.meta.env.VITE_TARGET !== 'web' && !container;
  const current = useSyncExternalStore(subscribe, read);
  const needsLoad = supported && current.status === null && !current.loading && current.error === null;
  useEffect(() => { if (needsLoad) void refreshAddonStatus(); }, [needsLoad]);
  const refresh = useCallback(() => (supported ? refreshAddonStatus() : Promise.resolve()), [supported]);
  if (!supported) return { status: UNAVAILABLE_ADDON_STATUS, loading: false, error: null, refresh };
  return {
    status: current.status, loading: current.loading || needsLoad, error: current.error,
    refresh,
  };
}

/** True when the add-on is installed and usable; false while still unknown. */
export function useAddonReady() {
  const { status } = useAddonStatus();
  return !!status && status.available && status.state === 'installed';
}
