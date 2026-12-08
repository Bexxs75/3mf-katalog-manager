import { useEffect, useSyncExternalStore } from 'react';
import { listFileImages } from '../lib/api/files';
import { traceImages } from '../lib/imageDiagnostics';
import type { ModelImages } from '../types';

const cache = new Map<string, ModelImages>();
const inFlight = new Set<string>();
const epochs = new Map<string, number>();
const listeners = new Set<() => void>();
let version = 0;
let invalidation = 0;
let generation = 0;
function notify() { version++; listeners.forEach(listener => listener()); }
const subscribe = (listener: () => void) => { listeners.add(listener); return () => { listeners.delete(listener); }; };

// Issue #103: an answer can fail or leave IDs out. Consumers that skipped those IDs because
// this request carried them would never ask again, so the card kept its placeholder. Such IDs
// are asked for again after a short pause (one shared timer, backoff), at most MAX_ATTEMPTS
// times each, so a picture that keeps missing causes no lasting load.
export const MAX_ATTEMPTS = 3;
const RETRY_BASE_MS = 250;
const failedAttempts = new Map<string, number>();
let retryTimer: ReturnType<typeof setTimeout> | null = null;

function scheduleRetry(attempt: number, ids: string[]) {
  if (retryTimer !== null) return;
  const delayMs = RETRY_BASE_MS * 2 ** Math.max(0, attempt - 1);
  traceImages('retry-scheduled', { ids, attempt, delayMs });
  retryTimer = setTimeout(() => {
    retryTimer = null;
    // Every mounted consumer runs again and asks for what it still lacks.
    invalidation++;
    notify();
  }, delayMs);
}

/** Counts a failed delivery per ID and schedules the retry for those still allowed one. */
function noteUndelivered(ids: string[]) {
  const retry: string[] = [];
  const givenUp: string[] = [];
  for (const id of ids) {
    const attempts = (failedAttempts.get(id) ?? 0) + 1;
    failedAttempts.set(id, attempts);
    (attempts < MAX_ATTEMPTS ? retry : givenUp).push(id);
  }
  if (givenUp.length) traceImages('gave-up', { ids: givenUp, attempts: MAX_ATTEMPTS });
  if (retry.length) scheduleRetry(Math.max(...retry.map(id => failedAttempts.get(id)!)), retry);
}

function resetRetries() {
  failedAttempts.clear();
  if (retryTimer !== null) { clearTimeout(retryTimer); retryTimer = null; }
}

/**
 * Asks again for every picture a mounted card still lacks, including those given up on. Called
 * after a reload that follows a removal: the new list does not bring the pictures back by itself,
 * and attempts that ran out while the other reloads were still busy must not leave a bare card.
 * Pictures already in the cache are kept.
 */
export function requestMissingModelImages() {
  resetRetries();
  invalidation++;
  traceImages('requested-missing', {});
  notify();
}

export function getModelImages(id: string) { return cache.get(id); }
export function invalidateModelImages(id: string) {
  cache.delete(id);
  epochs.set(id, (epochs.get(id) ?? 0) + 1);
  failedAttempts.delete(id);
  invalidation++;
  notify();
}
export function clearModelImages() {
  cache.clear();
  epochs.clear();
  resetRetries();
  generation++;
  invalidation++;
  traceImages('cleared', { generation });
  notify();
}

function schedule(callback: () => void): () => void {
  if (typeof window.requestIdleCallback === 'function') {
    const handle = window.requestIdleCallback(callback, { timeout: 100 });
    return () => window.cancelIdleCallback(handle);
  }
  const handle = window.setTimeout(callback, 16);
  return () => window.clearTimeout(handle);
}

/** Shared FIFO cache. Only mounted consumers request images; outstanding batches
 * can populate the cache after unmount, but invalidated responses are discarded. */
export function useModelImages(ids: string[]): ReadonlyMap<string, ModelImages> {
  useSyncExternalStore(subscribe, () => version);
  const key = JSON.stringify(ids);
  const invalidationAtRender = invalidation;
  useEffect(() => {
    let cancelled = false;
    let cancelScheduled = () => {};
    const remaining = [...new Set(JSON.parse(key) as string[])];
    const load = async () => {
      if (cancelled) return;
      const batch: string[] = [];
      const skipped: string[] = [];
      while (remaining.length && batch.length < 50) {
        const id = remaining.shift()!;
        if (cache.has(id) || (failedAttempts.get(id) ?? 0) >= MAX_ATTEMPTS) continue;
        // The request carrying it reports a failed delivery, which brings this run back.
        if (inFlight.has(id)) { skipped.push(id); continue; }
        batch.push(id);
      }
      if (skipped.length) traceImages('skipped-in-flight', { ids: skipped });
      if (batch.length) {
        const requestedGeneration = generation;
        const requestedEpochs = batch.map(id => epochs.get(id) ?? 0);
        const started = Date.now();
        batch.forEach(id => inFlight.add(id));
        traceImages('request', { ids: batch });
        let undelivered: string[] = [];
        try {
          const images = await listFileImages(batch);
          const returned = new Set(images.map(entry => entry.id));
          const deferred: string[] = [];
          for (const entry of images) {
            const index = batch.indexOf(entry.id);
            if (index < 0 || requestedGeneration !== generation || requestedEpochs[index] !== (epochs.get(entry.id) ?? 0)) continue;
            if (entry.deferred) { remaining.push(entry.id); deferred.push(entry.id); continue; }
            cache.set(entry.id, entry);
            failedAttempts.delete(entry.id);
            while (cache.size > 600) cache.delete(cache.keys().next().value!);
          }
          const missing = batch.filter(id => !returned.has(id));
          traceImages('response', { returned: images.length - deferred.length, missing, deferred, ms: Date.now() - started });
          if (requestedGeneration === generation) undelivered = missing;
          // A cancelled run no longer asks for its deferred entries; another run must.
          if (cancelled && deferred.length && requestedGeneration === generation) scheduleRetry(1, deferred);
        } catch (error) {
          console.error('[model-images] loading failed:', error);
          traceImages('error', { ids: batch, message: error instanceof Error ? error.message : String(error), ms: Date.now() - started });
          if (requestedGeneration === generation) undelivered = batch;
        } finally {
          batch.forEach(id => inFlight.delete(id));
          if (requestedGeneration !== generation || batch.some((id, index) => requestedEpochs[index] !== (epochs.get(id) ?? 0))) {
            traceImages('discarded', { ids: batch, reason: requestedGeneration !== generation ? 'cleared' : 'invalidated' });
            invalidation++;
          }
          if (undelivered.length) noteUndelivered(undelivered);
          notify();
        }
      }
      if (!cancelled && remaining.length) cancelScheduled = schedule(() => { void load(); });
    };
    cancelScheduled = schedule(() => { void load(); });
    return () => { cancelled = true; cancelScheduled(); };
  }, [key, invalidationAtRender]);
  return cache;
}
