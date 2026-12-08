import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest';
import { metadataBatch } from './metadataBatch';

vi.mock('./metadataErrors', () => ({ reportMetadataError: vi.fn() }));
import { reportMetadataError } from './metadataErrors';

describe('metadataBatch', () => {
  beforeEach(() => { vi.useFakeTimers(); vi.mocked(reportMetadataError).mockClear(); });
  afterEach(() => vi.useRealTimers());

  it('waits out a busy refusal and retries the same model instead of reporting it', async () => {
    const busy = { message: 'webWriteBusy', retryAfter: '1' };
    const calls: string[] = [];
    const action = vi.fn(async (id: string) => {
      calls.push(id);
      if (id === 'b' && calls.filter(c => c === 'b').length < 3) throw busy;
    });
    const run = metadataBatch(['a', 'b', 'c'], action, async () => {});
    await vi.advanceTimersByTimeAsync(5000);
    await run;
    expect(calls.filter(c => c === 'b')).toHaveLength(3);
    expect(reportMetadataError).not.toHaveBeenCalled();
  });

  it('reports other errors at once and keeps going with the rest', async () => {
    const action = vi.fn(async (id: string) => { if (id === 'a') throw new Error('boom'); });
    await metadataBatch(['a', 'b'], action, async () => {});
    expect(action).toHaveBeenCalledTimes(2);
    expect(reportMetadataError).toHaveBeenCalledOnce();
  });
});
