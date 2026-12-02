import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import type { PerspectiveCamera } from 'three';
import { PaintPreview } from './PaintPreview';
import { PaintStore } from './paintStore';
import { buildPaintMesh } from '../../lib/paintMesh';
import { modelToWorld, viewDirection } from '../../lib/planeDrag';
import { de } from '../../i18n/de';
import { show } from './testSupport';

const runtime = vi.hoisted(() => ({ render: vi.fn() }));
vi.mock('three', async importOriginal => {
  const actual = await importOriginal<typeof import('three')>();
  return { ...actual, WebGLRenderer: class {
    domElement = document.createElement('canvas');
    setPixelRatio() {} setSize() {} forceContextLoss() {} dispose() {}
    render = runtime.render;
  } };
});
beforeEach(() => {
  vi.useFakeTimers(); runtime.render.mockClear();
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => setTimeout(() => cb(performance.now()), 16));
  vi.stubGlobal('cancelAnimationFrame', (id: number) => clearTimeout(id));
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(600);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(500);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
});
afterEach(() => { cleanup(); vi.clearAllTimers(); vi.useRealTimers(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

it('keeps all paint views available, changes the real camera and resets framing without changing paint', () => {
  const add = vi.spyOn(OrbitControls.prototype, 'addEventListener');
  const meshes = [{ position: new Float32Array([0, 0, 0, 10, 0, 0, 0, 10, 0]), normal: null, index: new Uint32Array([0, 1, 2]) }];
  const box = { min: [0, 0, 0] as [number, number, number], max: [10, 10, 0] as [number, number, number] };
  const store = new PaintStore(meshes, [], box);
  store.mesh = buildPaintMesh(meshes, [], { targetEdgeMm: 100 });
  const colours = store.mesh.colors.slice();
  show(<PaintPreview store={store} viewBox={box} active />);
  act(() => vi.advanceTimersByTime(32));
  const camera = runtime.render.mock.lastCall![1] as PerspectiveCamera;
  const controls = add.mock.contexts[add.mock.calls.findIndex(([type]) => type === 'change')] as OrbitControls;
  const start = camera.position.clone();
  const zoom = camera.zoom;
  expect(screen.getByRole('toolbar', { name: de.splitViewToolbar })).toBeVisible();
  for (const [view, label] of [['top', de.splitViewTop], ['front', de.splitViewFront], ['side', de.splitViewSide], ['iso', de.splitView3d]] as const) {
    fireEvent.click(screen.getByRole('button', { name: label }));
    act(() => vi.advanceTimersByTime(32));
    const direction = camera.position.clone().sub(controls.target).normalize().toArray();
    modelToWorld(viewDirection(view)).forEach((value, i) => expect(direction[i]).toBeCloseTo(value, 5));
  }
  act(() => store.set({ mode: 'smart', angleDeg: 35 }));
  controls.target.set(20, 10, 5);
  camera.position.multiplyScalar(2); camera.zoom = 2;
  fireEvent.click(screen.getByRole('button', { name: de.viewerReset }));
  act(() => vi.advanceTimersByTime(160));
  camera.position.toArray().forEach((value, i) => expect(value).toBeCloseTo(start.toArray()[i], 5));
  expect(controls.target.toArray()).toEqual([0, 0, 0]);
  expect(camera.zoom).toBe(zoom);
  expect(store.mesh.colors).toEqual(colours);
  expect(store.strokes).toEqual([]);
});
