import { reportMetadataError } from './metadataErrors';
import { messageOf } from './errors';

/** A refusal for "too many requests / busy": the server names the wait in `retryAfter` (seconds). */
const isBusy = (error: unknown): error is { retryAfter: string } =>
  typeof error === 'object' && error !== null && (error as { message?: unknown }).message === 'webWriteBusy'
  && typeof (error as { retryAfter?: unknown }).retryAfter === 'string';
const MAX_BUSY_RETRIES = 120;

/**
 * Four workers, all outcomes collected; no fast-fail while requests are still running. The server
 * limits how fast one session may write, so a model refused as busy is tried again after the
 * announced wait instead of being reported as failed; a long selection just takes longer.
 * Failures are reported globally and also returned, so a caller that must not claim success can check.
 */
export async function runMetadataBatch<T>(ids: string[], action: (id: string) => Promise<T>, reconcile: () => Promise<unknown>) {
  const failures: string[] = [];
  let cursor = 0;
  await Promise.all(Array.from({ length: Math.min(4, ids.length) }, async () => {
    while (cursor < ids.length) {
      const id = ids[cursor++];
      for (let attempt = 0; ; attempt++) {
        try { await action(id); break; }
        catch (error) {
          if (isBusy(error) && attempt < MAX_BUSY_RETRIES) {
            const seconds = Number(error.retryAfter);
            await new Promise(resolve => setTimeout(resolve, (Number.isFinite(seconds) && seconds > 0 ? Math.min(seconds, 10) : 1) * 1000));
            continue;
          }
          failures.push(`${id}: ${messageOf(error)}`);
          break;
        }
      }
    }
  }));
  try { await reconcile(); }
  catch (error) { failures.push(messageOf(error)); }
  if (failures.length) reportMetadataError(failures.join('\n'));
  return failures;
}


/** Same, for callers that only need the global report. */
export async function metadataBatch<T>(ids: string[], action: (id: string) => Promise<T>, reconcile: () => Promise<unknown>): Promise<void> {
  await runMetadataBatch(ids, action, reconcile);
}
