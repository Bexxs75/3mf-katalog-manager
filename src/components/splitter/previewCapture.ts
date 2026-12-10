/** Longest edge of the picture of the 3D view handed to an AI, px. */
export const MAX_PREVIEW_EDGE = 512;

/** Draws the current frame and returns it as base64 PNG (no `data:` prefix), or `null` when there is none to give. */
export type PreviewCapture = () => Promise<string | null>;

const PNG_PREFIX = 'data:image/png;base64,';

/**
 * The 3D canvas, scaled so that neither edge is over {@link MAX_PREVIEW_EDGE}, as base64 PNG.
 * `background` fills what the canvas leaves transparent. Anything that does not come out as a
 * PNG (empty canvas, no 2D context, a browser that answers another type) gives `null`: a missing
 * picture is never replaced by an empty or a stale one.
 */
export function capturePng(source: HTMLCanvasElement, background: string | null): string | null {
  const { width, height } = source;
  if (!(width > 0) || !(height > 0)) return null;
  const scale = Math.min(1, MAX_PREVIEW_EDGE / Math.max(width, height));
  const target = document.createElement('canvas');
  target.width = Math.max(1, Math.round(width * scale));
  target.height = Math.max(1, Math.round(height * scale));
  const context = target.getContext('2d');
  if (!context) return null;
  context.imageSmoothingQuality = 'high';
  if (background) {
    context.fillStyle = background;
    context.fillRect(0, 0, target.width, target.height);
  }
  context.drawImage(source, 0, 0, target.width, target.height);
  const url = target.toDataURL('image/png');
  if (!url.startsWith(PNG_PREFIX) || url.length === PNG_PREFIX.length) return null;
  return url.slice(PNG_PREFIX.length);
}

/** How long a drawn frame may take before the window counts as not drawing, ms. */
const FRAME_WAIT_MS = 750;

/**
 * Whether the window is on screen: not hidden and drawing frames. A minimised window cannot be told
 * by its state on every system (Wayland tells a program nothing), but it gets no frames: the picture
 * of a view nobody sees is not given, instead of one drawn off screen.
 */
export function viewIsDrawing(waitMs = FRAME_WAIT_MS): Promise<boolean> {
  if (document.visibilityState === 'hidden' || typeof requestAnimationFrame !== 'function') return Promise.resolve(false);
  return new Promise(resolve => {
    const timer = setTimeout(() => resolve(false), waitMs);
    requestAnimationFrame(() => { clearTimeout(timer); resolve(true); });
  });
}
