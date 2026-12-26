import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import type { FileSplitResult, SplitResult } from '../../lib/api/splitter';
import { de } from '../../i18n/de';
import { SplitResultPreview } from './SplitResultPreview';
import { show } from './testSupport';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('./SplitPreview', () => ({ SplitPreview: (props: unknown) => <div data-testid="geometry">{JSON.stringify(props)}</div> }));
beforeEach(() => vi.mocked(invoke).mockReset());
function buffer(x: number, simplified = false) {
  const meshes = [{ vertexCount: 3, hasNormal: false, indexCount: 3 }];
  const header = JSON.stringify(simplified ? { meshes, palette: [], sourceTriangles: 9, simplified } : meshes);
  const bytes = new TextEncoder().encode(header + ' '.repeat((4 - header.length % 4) % 4));
  const data = new ArrayBuffer(4 + bytes.length + 48);
  new DataView(data).setUint32(0, bytes.length, true);
  new Uint8Array(data, 4, bytes.length).set(bytes);
  new Float32Array(data, 4 + bytes.length, 9).set([x, 0, 0, x + 1, 0, 0, x, 1, 1]);
  new Uint32Array(data, 4 + bytes.length + 36, 3).set([0, 1, 2]);
  return data;
}
const result: FileSplitResult = { sessionId: 's', files: ['a.3mf', 'b.3mf'], connectorParts: [] };
it('loads and decodes each session file in file order with radial spread and highlighting', async () => {
  let finish!: (value: ArrayBuffer) => void;
  vi.mocked(invoke).mockImplementationOnce(() => new Promise(resolve => { finish = resolve; })).mockResolvedValueOnce(buffer(10));
  const view = show(<SplitResultPreview result={result} planes={[]} spread={8} highlighted={1} />);
  expect(screen.getByRole('progressbar', { name: de.splitLoadingParts })).toBeVisible();
  // Both parts share the view's triangles.
  expect(invoke).toHaveBeenCalledWith('splitter_session_geometry', { sessionId: 's', file: 'a.3mf', budget: 750_000 });
  expect(invoke).toHaveBeenCalledWith('splitter_session_geometry', { sessionId: 's', file: 'b.3mf', budget: 750_000 });
  await act(async () => finish(buffer(0)));
  const geometry = JSON.parse(screen.getByTestId('geometry').textContent!);
  expect(geometry.resultParts.map((p: { direction: number[] }) => p.direction)).toEqual([[-1, 0, 0], [1, 0, 0]]);
  expect(geometry.meshes[0].position['0']).toBe(0);
  expect(geometry.meshes[1].position['0']).toBe(10);
  expect(geometry.spread).toBe(8);
  expect(geometry.highlighted).toBe(1);
  expect(geometry.planes).toEqual([]);
  expect(screen.queryByRole('progressbar')).toBeNull();
  view.unmount();
});
it('uses cut sides and normals for plane results', async () => {
  const cut: SplitResult = { sessionId: 'cut', backend: 'kernel', exact: true, capped: true, parts: [1, -1].map((side, index) => ({
    index, file: `${index}.3mf`, triangles: 1, volumeMm3: 10, bboxMin: [0, 0, 0], bboxMax: [1, 1, 1], sides: [side], watertight: true,
  })) };
  vi.mocked(invoke).mockResolvedValue(buffer(0));
  show(<SplitResultPreview result={cut} planes={[{ origin: [0, 0, 0], normal: [0, 0, 1] }]} spread={4} highlighted={null} />);
  const geometry = JSON.parse((await screen.findByTestId('geometry')).textContent!);
  expect(geometry.resultParts.map((p: { direction: number[] }) => p.direction)).toEqual([[0, 0, 0.5], [0, 0, -0.5]]);
});
it('shows translated errors and retries failed geometry', async () => {
  vi.mocked(invoke).mockRejectedValue({ message: 'splitterFailed', expected: true, params: ['splitterErrGeometryFailed'] });
  show(<SplitResultPreview result={result} planes={[]} spread={0} highlighted={null} />);
  expect(await screen.findByRole('alert')).toHaveTextContent(de.splitterErrGeometryFailed);
  vi.mocked(invoke).mockResolvedValue(buffer(0));
  fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
  await screen.findByTestId('geometry');
});
it('ignores late responses from a replaced result', async () => {
  let finish!: (value: ArrayBuffer) => void;
  vi.mocked(invoke).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const view = show(<SplitResultPreview result={{ ...result, files: ['old.3mf'] }} planes={[]} spread={0} highlighted={null} />);
  view.unmount();
  vi.mocked(invoke).mockResolvedValue(buffer(20));
  show(<SplitResultPreview result={{ ...result, sessionId: 'new', files: ['new.3mf'] }} planes={[]} spread={0} highlighted={null} />);
  await screen.findByTestId('geometry');
  await act(async () => finish(buffer(0)));
  await waitFor(() => expect(JSON.parse(screen.getByTestId('geometry').textContent!).meshes[0].position['0']).toBe(20));
});

it('says when a part is shown simplified', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(buffer(0, true)).mockResolvedValueOnce(buffer(10));
  show(<SplitResultPreview result={result} planes={[]} spread={0} highlighted={null} />);
  await screen.findByTestId('geometry');
  expect(screen.getByRole('note')).toHaveTextContent(de.splitResultPreviewSimplified);
});

it('shows no note when every part is complete', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(buffer(0)).mockResolvedValueOnce(buffer(10));
  show(<SplitResultPreview result={result} planes={[]} spread={0} highlighted={null} />);
  await screen.findByTestId('geometry');
  expect(screen.queryByRole('note')).toBeNull();
});

it('separates colour files with coincident geometry even when their plate numbers match', async () => {
  vi.mocked(invoke).mockResolvedValue(buffer(100));
  show(<SplitResultPreview result={{
    ...result,
    plates: { 'a.3mf': 0, 'b.3mf': 0 },
    partColors: {
      'a.3mf': { color: '#ff0000', filament: 1 },
      'b.3mf': { color: '#0000ff', filament: 2 },
    },
    partDetails: { 'a.3mf': { role: 'base', volumeMm3: 1, solids: 1 }, 'b.3mf': { role: 'color', volumeMm3: 1, solids: 1 } },
  }} planes={[]} spread={0} highlighted={1} />);
  const geometry = JSON.parse((await screen.findByTestId('geometry')).textContent!);
  expect(geometry.meshes[0].position['0']).toBe(100);
  expect(geometry.meshes[1].position['0']).toBe(121);
  expect(geometry.resultParts.map((p: { color: string }) => p.color)).toEqual(['#ff0000', '#0000ff']);
  expect(geometry.resultParts.map((p: { firstMesh: number }) => p.firstMesh)).toEqual([0, 1]);
  expect(geometry.spread).toBe(0);
  expect(geometry.highlighted).toBe(1);
});

// #63: patch and interlock set partColors (and connectorParts) too, but have many parts and no partDetails.
it.each(['patch', 'interlock'])('keeps the many parts of a %s result in place instead of a plate width apart', async method => {
  const files = Array.from({ length: 95 }, (_, i) => `p${i}.3mf`);
  vi.mocked(invoke).mockResolvedValue(buffer(100));
  show(<SplitResultPreview result={{
    sessionId: 's', files, plates: Object.fromEntries(files.map(file => [file, 0])),
    connectorParts: method === 'interlock' ? files.map(file => ({ file, partId: 'x', objectId: null, caps: [] })) : [],
    partColors: Object.fromEntries(files.map((file, i) => [file, { color: '#ff0000', filament: i % 4 + 1 }])),
  }} planes={[]} spread={0} highlighted={null} />);
  const geometry = JSON.parse((await screen.findByTestId('geometry')).textContent!);
  expect(geometry.meshes).toHaveLength(95);
  expect(geometry.meshes.every((mesh: { position: Record<string, number> }) => mesh.position['0'] === 100)).toBe(true);
});
it('still lays three colour layers side by side', async () => {
  const files = ['l0.3mf', 'l1.3mf', 'l2.3mf'];
  vi.mocked(invoke).mockResolvedValue(buffer(100));
  show(<SplitResultPreview result={{
    sessionId: 's', files, connectorParts: [],
    partColors: Object.fromEntries(files.map((file, i) => [file, { color: '#00ff00', filament: i + 1 }])),
    partDetails: Object.fromEntries(files.map((file, i) => [file, { role: i ? 'color' : 'base', volumeMm3: 1, solids: 1 }])),
  }} planes={[]} spread={0} highlighted={null} />);
  const geometry = JSON.parse((await screen.findByTestId('geometry')).textContent!);
  expect(geometry.meshes.map((mesh: { position: Record<string, number> }) => mesh.position['0'])).toEqual([100, 121, 142]);
});

it('moves both bounded tops up and the remainder down', async () => {
  const cut: SplitResult = { sessionId: 'cut', backend: 'kernel', exact: true, capped: true, parts: [[1,-1], [-1,1], [-1,-1]].map((sides, index) => ({
    index, file: `${index}.3mf`, triangles: 1, volumeMm3: 10, bboxMin: [0, 0, 0], bboxMax: [1, 1, 1], sides, watertight: true,
  })) };
  vi.mocked(invoke).mockResolvedValue(buffer(0));
  show(<SplitResultPreview result={cut} planes={[0, 20].map(x => ({
    origin: [x, 0, 20], normal: [0, 0, 1], region: { shape: 'rect', width: 12, height: 12, centerU: 0, centerV: 0, rotationDeg: 0 },
  }))} spread={4} highlighted={null} />);
  const geometry = JSON.parse((await screen.findByTestId('geometry')).textContent!);
  expect(geometry.resultParts).toMatchObject([1, 1, -1].map(side => ({ side, direction: [0, 0, side / 2] })));
});

it('separates all four layers of three stacked bounded cuts', async () => {
  const cut: SplitResult = { sessionId: 'cut', backend: 'kernel', exact: true, capped: true, parts: [[1,1,1], [1,1,-1], [1,-1,-1], [-1,-1,-1]].map((sides, index) => ({
    index, file: `${index}.3mf`, triangles: 1, volumeMm3: 10, bboxMin: [0, 0, 0], bboxMax: [1, 1, 1], sides, watertight: true,
  })) };
  vi.mocked(invoke).mockResolvedValue(buffer(0));
  show(<SplitResultPreview result={cut} planes={[10, 20, 30].map(z => ({
    origin: [0, 0, z], normal: [0, 0, 1], region: { shape: 'rect', width: 12, height: 12, centerU: 0, centerV: 0, rotationDeg: 0 },
  }))} spread={4} highlighted={null} />);
  const geometry = JSON.parse((await screen.findByTestId('geometry')).textContent!);
  expect(geometry.resultParts).toMatchObject([3, 2, 1, -1].map(n => ({ side: Math.sign(n), direction: [0, 0, n / 2] })));
});
