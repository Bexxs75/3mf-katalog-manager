import { render } from '@testing-library/react';
import { vi } from 'vitest';
import type { ReactNode } from 'react';
import { LanguageProviderWithDiagnostics } from '../../test/renderWithDiagnostics';
import type { AnalyzeColorsResult, FileSplitResult, FitResult } from '../../lib/api/splitter';

export function show(node: ReactNode) {
  localStorage.setItem('3mf-katalog-language', 'de');
  return render(<LanguageProviderWithDiagnostics>{node}</LanguageProviderWithDiagnostics>);
}
export const props = () => ({ fileId: '7', onBusy: vi.fn(), onResult: vi.fn() });
export const analyzed: AnalyzeColorsResult = { objects: [{ objectId: 42, islandCount: 2, rating: 'yellow', reasons: ['jagged_borders'], warnings: [],
  islands: [{ islandId: 1, filament: 1, triangles: 2, areaMm2: 12, zRangeMm: [0, 2] }, { islandId: 2, filament: 2, triangles: 3, areaMm2: 24, zRangeMm: [0, 2] }],
  savings: { before: { changes: 100, timeSeconds: 600, filamentGrams: 20 }, after: { changes: 0, timeSeconds: 60, filamentGrams: 10 }, plates: 2, savedTimeSeconds: 540, savedFilamentGrams: 10 },
}] };
const identity = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
/** Two halves of a 10 × 10 × 2 box, cut at z = 1; side A (below) is part 1. */
export const fit: FitResult = { runId: 'run', alreadyFits: false, parts: 0, files: [], plans: [{ objectId: 42, plan: {
  partCount: 2, allFit: true,
  cuts: [{ index: 0, node: 0, plane: { point: [0, 0, 1], normal: [0, 0, 1] } }],
  nodes: [
    { id: 0, parent: null, side: null, cut: 0, part: null, centroid: [0, 0, 1] },
    { id: 1, parent: 0, side: 'A', cut: null, part: 0, centroid: [0, 0, 0.5] },
    { id: 2, parent: 0, side: 'B', cut: null, part: 1, centroid: [0, 0, 1.5] },
  ],
  parts: [
    { index: 0, node: 1, fits: true, placement: { rotation: identity, footprint: [10, 10], height: 1 } },
    { index: 1, node: 2, fits: true, placement: { rotation: identity, footprint: [10, 10], height: 1 } },
  ],
  faces: [{ number: 12, areaMm2: 100, normal: [0, 0, 1], labels: [{ label: 'A12', part: 0 }, { label: 'B12', part: 1 }] }],
} }] };
export const source: FileSplitResult = { sessionId: 'previous', files: ['part-02.3mf', 'part-01.3mf'], connectorParts: [
  { file: 'part-01.3mf', partId: 'a', objectId: 42, caps: [{ capId: 'cap-a', plane: 0, areaMm2: 100, centroid: [0, 0, 1], normal: [0, 0, 1], pair: { partId: 'b', capId: 'cap-b' } }] },
  { file: 'part-02.3mf', partId: 'b', objectId: 43, caps: [{ capId: 'cap-b', plane: 0, areaMm2: 100, centroid: [0, 0, 1], normal: [0, 0, -1], pair: { partId: 'a', capId: 'cap-a' } }] },
] };
export const failed = { message: 'splitterFailed', expected: true, params: ['splitterErrGeometryFailed'] };
