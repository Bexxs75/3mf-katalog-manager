import type { MutableRefObject } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Box } from '../../lib/splitPlanes';
import { capturePng, MAX_PREVIEW_EDGE, type PreviewCapture } from './previewCapture';
import { SplitPreview } from './SplitPreview';
import { show } from './testSupport';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));
vi.mock('../../lib/api/printers', () => ({ listPrinters: vi.fn(() => new Promise(() => {})) }));

const box: Box = { min: [0, 0, 0], max: [20, 10, 40] };
const meshes = [{ position: new Float32Array([0, 0, 0, 20, 0, 0, 20, 10, 40, 0, 10, 40]), normal: null, index: new Uint32Array([0, 1, 2, 0, 2, 3]) }];

/** jsdom has no canvas: a pair of stand-ins that records what is drawn and answers `toDataURL`. */
function fakeCanvases(dataUrl: string, context: object | null = {}) {
  const drawn: unknown[][] = [];
  const out = {
    width: 0, height: 0,
    getContext: () => (context === null ? null : { fillStyle: '', imageSmoothingQuality: '', fillRect: vi.fn(), drawImage: (...args: unknown[]) => { drawn.push(args); }, ...context }),
    toDataURL: vi.fn(() => dataUrl),
  };
  vi.spyOn(document, 'createElement').mockImplementation(((tag: string) => (tag === 'canvas' ? out : document.createElementNS('http://www.w3.org/1999/xhtml', tag))) as typeof document.createElement);
  return { out, drawn };
}
const source = (width: number, height: number) => ({ width, height }) as HTMLCanvasElement;

afterEach(() => { vi.restoreAllMocks(); });

describe('capturePng', () => {
  it('capture_returns_png_not_larger_than_512px', () => {
    const { out, drawn } = fakeCanvases('data:image/png;base64,QUJD');
    for (const [w, h, ew, eh] of [[1600, 900, 512, 288], [900, 1600, 288, 512], [300, 200, 300, 200], [512, 512, 512, 512]]) {
      const from = source(w, h);
      expect(capturePng(from, '#ccc')).toBe('QUJD');
      expect([out.width, out.height]).toEqual([ew, eh]);
      expect(Math.max(out.width, out.height)).toBeLessThanOrEqual(MAX_PREVIEW_EDGE);
      expect(drawn[drawn.length - 1]).toEqual([from, 0, 0, ew, eh]);
    }
  });

  it('hands out nothing unless the canvas gave a png picture', () => {
    fakeCanvases('data:,');
    expect(capturePng(source(100, 100), null)).toBeNull();
    fakeCanvases('data:image/jpeg;base64,QUJD');
    expect(capturePng(source(100, 100), null)).toBeNull();
    fakeCanvases('data:image/png;base64,');
    expect(capturePng(source(100, 100), null)).toBeNull();
    fakeCanvases('data:image/png;base64,QUJD', null);
    expect(capturePng(source(100, 100), null)).toBeNull();
    fakeCanvases('data:image/png;base64,QUJD');
    expect(capturePng(source(0, 100), null)).toBeNull();
    expect(capturePng(source(100, 0), null)).toBeNull();
  });
});

describe('SplitPreview capture', () => {
  it('has nothing to capture without WebGL, so the answer is null', async () => {
    const captureRef: MutableRefObject<PreviewCapture | null> = { current: async () => 'stale' };
    show(<SplitPreview meshes={meshes} box={box} planes={[]} selected={0} spread={0} showCaps captureRef={captureRef} />);
    expect(await (captureRef.current?.() ?? Promise.resolve(null))).toBeNull();
  });

  it('lets go of the capture when the preview goes away', () => {
    const captureRef: MutableRefObject<PreviewCapture | null> = { current: null };
    const view = show(<SplitPreview meshes={meshes} box={box} planes={[]} selected={0} spread={0} showCaps captureRef={captureRef} />);
    view.unmount();
    expect(captureRef.current).toBeNull();
  });
});
