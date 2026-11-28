import { debug as logDebug } from './logger';
import { getVerboseLogging } from './api/diagnostics';

/**
 * Opt-in trace of the preview image loading (issue #103). Off by default. It is on when
 * - the localStorage switch `katalog.debugImages` is `1` (developer tools), or
 * - the desktop "verbose log" (Settings › Info) is on; then the lines also reach the log file.
 * Lines hold catalog IDs, counts and times only, never names or paths.
 */
const SWITCH_KEY = 'katalog.debugImages';
const VERBOSE_RECHECK_MS = 60_000;
let verbose = false;
let verboseCheckedAt = -Infinity;

function localSwitch(): boolean {
  try { return globalThis.localStorage?.getItem(SWITCH_KEY) === '1'; } catch { return false; }
}

function refreshVerbose() {
  if (import.meta.env.VITE_TARGET === 'web') return;
  const now = Date.now();
  if (now - verboseCheckedAt < VERBOSE_RECHECK_MS) return;
  verboseCheckedAt = now;
  void Promise.resolve().then(getVerboseLogging).then(state => { verbose = state?.enabled === true; }, () => { verbose = false; });
}

export function imageDiagnosticsEnabled(): boolean {
  refreshVerbose();
  return verbose || localSwitch();
}

export function traceImages(event: string, details: Record<string, unknown>) {
  if (!imageDiagnosticsEnabled()) return;
  const line = `[model-images] ${new Date().toISOString()} ${event} ${JSON.stringify(details)}`;
  console.debug(line);
  void Promise.resolve().then(() => logDebug(line)).catch(() => {});
}

/** Tests only. */
export function resetImageDiagnostics() { verbose = false; verboseCheckedAt = -Infinity; }
