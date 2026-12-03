import { invoke } from './transport';

/** Two frames let the browser paint the mounted, themed surface before showing it. */
export function showAfterPaint(command = 'frontend_ready'): () => void {
  let cancelled = false;
  let frame = 0;
  void document.fonts?.ready.then(() => paint());
  if (!document.fonts) paint();
  function paint() {
    if (cancelled) return;
    frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => {
        if (!cancelled && import.meta.env.VITE_TARGET !== 'web' && '__TAURI_INTERNALS__' in window) {
          void invoke(command).catch(error => console.warn('[startup] showing window failed:', error));
        }
      });
    });
  }
  return () => { cancelled = true; cancelAnimationFrame(frame); };
}
