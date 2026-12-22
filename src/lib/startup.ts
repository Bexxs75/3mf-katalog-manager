import { info } from './logger';
import { invoke } from './transport';

/** If the frames never run (a hidden window can pause them), the show signal follows this long after the fonts. */
export const PAINT_FALLBACK_MS = 120;
/**
 * Waiting for `document.fonts.ready` was the only step here without a timer of its own: if it never settles in a hidden
 * window, the page never asks to be shown. On the Windows CI runner no settings window ever reported ready (the
 * backend's 3 s reserve showed every one, refs #199); why is not proven yet, the log line in `signal` tells.
 * Paint is scheduled after this long anyway.
 */
export const FONTS_WAIT_MS = 500;

/** Two frames let the browser paint the mounted, themed surface before showing it; a timer keeps a window without frames from waiting forever. */
/** `onShown` runs once the native side has been told (the window becomes visible about then). */
export function showAfterPaint(command = 'frontend_ready', onShown?: () => void): () => void {
  let cancelled = false;
  let done = false;
  let scheduled = false;
  let frame = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let fontsTimer: ReturnType<typeof setTimeout> | undefined;
  const mountedAt = Date.now();
  let fonts = '';
  function signal(by: 'frames' | 'paint timer') {
    if (cancelled || done) return;
    done = true;
    clearTimeout(timer);
    clearTimeout(fontsTimer);
    cancelAnimationFrame(frame);
    if (import.meta.env.VITE_TARGET !== 'web' && '__TAURI_INTERNALS__' in window) {
      void invoke(command).catch(error => console.warn('[startup] showing window failed:', error)).finally(() => onShown?.());
      // Which path asked to be shown and how long after mounting (refs #199: hidden windows on Windows CI never did).
      void info(`[startup] ${command} ${Date.now() - mountedAt} ms after mount (fonts: ${fonts}, signal: ${by})`).catch(() => {});
    } else onShown?.();
  }
  // Once only: the fonts and the fonts timer may both arrive.
  function paint(source: 'ready' | 'timer' | 'unsupported') {
    if (cancelled || scheduled) return;
    scheduled = true;
    fonts = source;
    clearTimeout(fontsTimer);
    frame = requestAnimationFrame(() => { frame = requestAnimationFrame(() => signal('frames')); });
    timer = setTimeout(() => signal('paint timer'), PAINT_FALLBACK_MS);
  }
  if (document.fonts) {
    fontsTimer = setTimeout(() => paint('timer'), FONTS_WAIT_MS);
    void document.fonts.ready.then(() => paint('ready'));
  } else paint('unsupported');
  return () => { cancelled = true; clearTimeout(timer); clearTimeout(fontsTimer); cancelAnimationFrame(frame); };
}
