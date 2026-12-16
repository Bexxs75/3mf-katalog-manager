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
