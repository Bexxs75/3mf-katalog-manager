import { uiSettings } from '../lib/uiSettings';
import { beforeEach, afterEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor } from '@testing-library/react';
import * as THREE from 'three';
import { invoke } from '@tauri-apps/api/core';
import { LanguageProvider } from '../i18n/LanguageContext';
import { ModelViewer } from './ModelViewer';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('../diagnostics/ReportProblemLink', () => ({ ReportProblemLink: () => <button>Problem melden</button> }));
vi.mock('../hooks/useModelImages', () => ({ useModelImages: () => new Map() }));
let scene: THREE.Scene;
const forceContextLoss = vi.fn();
const lutDispose = vi.fn();
const lut = { dispose: lutDispose };
const materialProperties = vi.fn((_material: THREE.Material) => ({ uniforms: { dfgLUT: { value: lut } } }));
vi.mock('three', async (importOriginal) => {
  const actual = await importOriginal<typeof import('three')>();
  return { ...actual, WebGLRenderer: function () {
    return { domElement: document.createElement('canvas'), setPixelRatio: vi.fn(), setSize: vi.fn(),
      properties: { get: (material: THREE.Material) => materialProperties(material) },
      render: (s: THREE.Scene) => { scene = s; }, forceContextLoss, dispose: vi.fn() };
  } };
});
function buffer(colors = true, extra: Record<string, unknown> = {}) {
  const header = { meshes: [{ vertexCount: 3, hasNormal: false, indexCount: 3,
    objectName: 'Topf', ...(colors ? { groups: [{ start: 0, count: 3, colorIndex: 0 }] } : {}) }],
    palette: colors ? [{ name: 'Terrakotta', color: '#c8643c' }] : [], ...extra };
  const json = new TextEncoder().encode(JSON.stringify(header));
  const length = Math.ceil(json.length / 4) * 4;
  const result = new ArrayBuffer(4 + length + 48);
  new DataView(result).setUint32(0, length, true);
  new Uint8Array(result, 4, length).fill(32);
  new Uint8Array(result, 4, json.length).set(json);
  new Float32Array(result, 4 + length, 9).set([0, 0, 0, 1, 0, 0, 0, 1, 0]);
  new Uint32Array(result, 4 + length + 36, 3).set([0, 1, 2]);
  return result;
}
function modelMesh() {
  const object = scene.children.find(child => child instanceof THREE.Group)!;
  return object.children[0] as THREE.Mesh<THREE.BufferGeometry, THREE.MeshStandardMaterial | THREE.MeshStandardMaterial[]>;
}
function page(detail = true, id = 'a') {
  return <LanguageProvider><div data-app="light"><ModelViewer fileId={id} showRotationControls={detail}
    needsSnapshot={false} onSnapshotCaptured={vi.fn()} /></div></LanguageProvider>;
}
beforeEach(() => {
  materialProperties.mockReset().mockReturnValue({ uniforms: { dfgLUT: { value: lut } } });
  vi.mocked(invoke).mockReset().mockResolvedValue(buffer());
  vi.spyOn(console, 'error').mockImplementation(() => {});
  uiSettings.setItem('3mf-katalog-language', 'de');
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
  vi.stubGlobal('requestAnimationFrame', vi.fn(() => 1));
  vi.stubGlobal('cancelAnimationFrame', vi.fn());
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
});
afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); });

function singleMaterial() { return modelMesh().material as THREE.MeshStandardMaterial; }
const setMode = (mode: string) => act(() => { uiSettings.setItem('3mf-katalog-viewer-color-mode', mode); });

describe('viewer color setting', () => {
  afterEach(() => { uiSettings.removeItem('3mf-katalog-viewer-color-mode'); uiSettings.removeItem('3mf-katalog-viewer-custom-color'); });

  it('keeps the file colors and the switch by default', async () => {
    render(page());
    await screen.findByRole('button', { name: 'Einfarbig' });
    expect(Array.isArray(modelMesh().material)).toBe(true);
  });

  it('shows one gray without switch or legend and returns to file colors at once', async () => {
    uiSettings.setItem('3mf-katalog-viewer-color-mode', 'gray');
    render(page());
    await waitFor(() => expect(Array.isArray(modelMesh().material)).toBe(false));
    expect(singleMaterial().color.getHexString()).toBe('9a9fa5');
    expect(screen.queryByRole('button', { name: 'Einfarbig' })).not.toBeInTheDocument();
    expect(screen.queryByText('Terrakotta')).not.toBeInTheDocument();
    setMode('file');
    expect(Array.isArray(modelMesh().material)).toBe(true);
    await screen.findByRole('button', { name: 'Einfarbig' });
  });

  it('follows the custom color of an open viewer and ignores an invalid stored value', async () => {
    render(page());
    await screen.findByRole('button', { name: 'Einfarbig' });
    act(() => { uiSettings.setItem('3mf-katalog-viewer-custom-color', '#3366cc'); });
    setMode('custom');
    expect(singleMaterial().color.getHexString()).toBe('3366cc');
    act(() => { uiSettings.setItem('3mf-katalog-viewer-custom-color', 'blau'); });
    expect(singleMaterial().color.getHexString()).toBe('d0603f');
  });

  it('takes the preview image in file colors even when the view no longer asks for one (race with another view)', async () => {
    uiSettings.setItem('3mf-katalog-viewer-color-mode', 'gray');
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal('requestAnimationFrame', vi.fn((cb: FrameRequestCallback) => { frames.push(cb); return frames.length; }));
    const seen: { array: boolean; color: string }[] = [];
    const captured = vi.fn();
    vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockImplementation(() => {
      const material = modelMesh().material;
      seen.push({ array: Array.isArray(material), color: Array.isArray(material) ? (material[1] as THREE.MeshStandardMaterial).color.getHexString() : (material as THREE.MeshStandardMaterial).color.getHexString() });
      return 'data:image/png;base64,AAAA';
    });
    const ui = (needs: boolean) => <LanguageProvider><div data-app="light"><ModelViewer fileId="race" showRotationControls={false}
      needsSnapshot={needs} onSnapshotCaptured={captured} /></div></LanguageProvider>;
    const view = render(ui(true));
    await waitFor(() => expect(frames.length).toBeGreaterThan(0));
    // The background capture finished first: this view is told that no snapshot is needed any more.
    view.rerender(ui(false));
    await waitFor(() => expect(Array.isArray(modelMesh().material)).toBe(false));
    act(() => { frames.splice(0).forEach(cb => cb(0)); });
    act(() => { frames.splice(0).forEach(cb => cb(0)); });
    await waitFor(() => expect(captured).toHaveBeenCalled());
    expect(seen).toEqual([{ array: true, color: 'c8643c' }]);
    // Afterwards the view shows the setting again.
    expect(Array.isArray(modelMesh().material)).toBe(false);
    expect(singleMaterial().color.getHexString()).toBe('9a9fa5');
  });
});
