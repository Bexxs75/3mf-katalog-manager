import { expect, it, vi } from 'vitest';
import { SplitPreview } from './SplitPreview';
import { show } from './testSupport';

vi.mock('../../lib/api/printers', () => ({ listPrinters: vi.fn(() => new Promise(() => {})) }));

const runtime = vi.hoisted(() => ({ render: vi.fn() }));
vi.mock('three', async importOriginal => {
  const actual = await importOriginal<typeof import('three')>();
  return { ...actual, WebGLRenderer: class {
    domElement = document.createElement('canvas');
    setPixelRatio() {} setSize() {} forceContextLoss() {} dispose() {}
    render = runtime.render;
  } };
});

it('renders the first SplitPreview frame synchronously on mount', () => {
  const meshes = [{ position: new Float32Array([0, 0, 0, 10, 0, 0, 0, 10, 0]), normal: null, index: new Uint32Array([0, 1, 2]) }];
  const view = show(<SplitPreview meshes={meshes} box={{ min: [0, 0, 0], max: [10, 10, 0] }} planes={[]} selected={0} spread={0} showCaps />);
  expect(runtime.render).toHaveBeenCalledOnce();
  view.unmount();
});

it('draws only the planned figure and isolates its labels', () => {
  const mesh = { position: new Float32Array([0, 0, 0, 10, 0, 0, 0, 10, 0]), normal: null, index: new Uint32Array([0, 1, 2]) };
  const other = { ...mesh, position: mesh.position.slice() };
  const view = show(<SplitPreview meshes={[mesh, other]} box={{ min: [0, 0, 0], max: [10, 10, 0] }} planes={[]} selected={-1} spread={0} showCaps
    figures={{ ofMesh: [2, 1], chosen: null, hovered: null }}
    fitParts={[{ objectId: 1, clips: [], anchor: [0, 0, 0], label: '1', fits: true, tilted: false, plate: 0, toBed: null }]} />);
  const scene: import('three').Scene = runtime.render.mock.calls[runtime.render.mock.calls.length - 1][0];
  const drawn: unknown[] = [];
  scene.traverse(node => {
    const positions = (node as import('three').Mesh).geometry?.getAttribute('position')?.array;
    if (positions === mesh.position || positions === other.position) drawn.push(positions);
  });
  expect.soft(drawn).toHaveLength(1);
  expect(drawn[drawn.length - 1]).toBe(other.position);
  expect(view.container.querySelector('.pointer-events-none.overflow-hidden')).toHaveClass('isolate');
});
