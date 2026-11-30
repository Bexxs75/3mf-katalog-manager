/**
 * Rough memory need of the splitter engine for a model: bytes per triangle of the source, measured
 * on a cut of a 5.7 million triangle model that peaked at about 2.4 GB.
 */
export const BYTES_PER_TRIANGLE = 420;

/** Share of the free memory a cut may take before the window warns (the system needs the rest). */
const SAFE_SHARE = 0.8;

export const estimatedBytes = (triangles: number): number => Math.max(0, triangles) * BYTES_PER_TRIANGLE;

/** Whether a model of `triangles` would most likely not fit in `available` bytes; false while unknown. */
export function memoryTight(triangles: number, available: number | null): boolean {
  if (available === null || !Number.isFinite(available) || available <= 0 || triangles <= 0) return false;
  return estimatedBytes(triangles) > available * SAFE_SHARE;
}
