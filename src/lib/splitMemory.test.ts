import { describe, expect, it } from 'vitest';
import { BYTES_PER_TRIANGLE, estimatedBytes, memoryTight } from './splitMemory';

const GB = 1e9;

describe('splitMemory', () => {
  it('estimates about 2.4 GB for the measured 5.7 million triangle model', () => {
    expect(estimatedBytes(5_700_000) / GB).toBeCloseTo(2.39, 2);
    expect(estimatedBytes(-5)).toBe(0);
    expect(BYTES_PER_TRIANGLE).toBe(420);
  });

  it('warns only when the estimate takes more than 80 % of the free memory', () => {
    expect(memoryTight(5_700_000, 2 * GB)).toBe(true);
    expect(memoryTight(5_700_000, 2.9 * GB)).toBe(true);
    expect(memoryTight(5_700_000, 3.1 * GB)).toBe(false);
    expect(memoryTight(100_000, 1 * GB)).toBe(false);
  });

  it('stays silent while the free memory or the model size is unknown', () => {
    expect(memoryTight(5_700_000, null)).toBe(false);
    expect(memoryTight(5_700_000, 0)).toBe(false);
    expect(memoryTight(0, 1)).toBe(false);
    expect(memoryTight(5_700_000, Number.NaN)).toBe(false);
  });
});
