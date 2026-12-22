import { invoke } from './transport';

/** If the frames never run (a hidden window can pause them), the show signal follows this long after the fonts. */
export const PAINT_FALLBACK_MS = 120;

/** Two frames let the browser paint the mounted, themed surface before showing it; a timer keeps a window without frames from waiting forever. */
/** `onShown` runs once the native side has been told (the window becomes visible about then). */
export function showAfterPaint(command = 'frontend_ready', onShown?: () => void): () => void {
  let cancelled = false;
  let done = false;
  let frame = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  function signal() {
    if (cancelled || done) return;
    done = true;
    clearTimeout(timer);
    cancelAnimationFrame(frame);
    if (import.meta.env.VITE_TARGET !== 'web' && '__TAURI_INTERNALS__' in window) {
      void invoke(command).catch(error => console.warn('[startup] showing window failed:', error)).finally(() => onShown?.());
    } else onShown?.();
  }
  function paint() {
    if (cancelled) return;
    frame = requestAnimationFrame(() => { frame = requestAnimationFrame(signal); });
    timer = setTimeout(signal, PAINT_FALLBACK_MS);
  }
  void document.fonts?.ready.then(paint);
  if (!document.fonts) paint();
  return () => { cancelled = true; clearTimeout(timer); cancelAnimationFrame(frame); };
}
