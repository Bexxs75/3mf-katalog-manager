import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { PAINT_FALLBACK_MS, showAfterPaint } from './startup';
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn().mockResolvedValue(undefined) }));
let frames: FrameRequestCallback[];
beforeEach(() => {
  frames = [];
  Object.defineProperty(window, '__TAURI_INTERNALS__', {value: {}, configurable: true});
  vi.stubGlobal('requestAnimationFrame', vi.fn(callback => { frames.push(callback); return frames.length; }));
  vi.stubGlobal('cancelAnimationFrame', vi.fn());
  vi.mocked(invoke).mockClear();
});
afterEach(() => { delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__; vi.unstubAllGlobals(); });
it('waits for two frames before the native show signal', () => {
  showAfterPaint();
  expect(invoke).not.toHaveBeenCalled();
  frames.shift()!(0);
  expect(invoke).not.toHaveBeenCalled();
  frames.shift()!(1);
  expect(invoke).toHaveBeenCalledExactlyOnceWith('frontend_ready');
});
it('shows after the timer when no frame ever runs, and only once', () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    showAfterPaint('settings_window_ready');
    vi.advanceTimersByTime(PAINT_FALLBACK_MS - 1);
    expect(invoke).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(invoke).toHaveBeenCalledExactlyOnceWith('settings_window_ready');
    frames.forEach((frame, index) => frame(index));
    expect(invoke).toHaveBeenCalledTimes(1);
  } finally { vi.useRealTimers(); }
});
it('does not signal twice when the frames win the race', () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    showAfterPaint();
    frames.shift()!(0);
    frames.shift()!(1);
    vi.advanceTimersByTime(PAINT_FALLBACK_MS * 2);
    expect(invoke).toHaveBeenCalledExactlyOnceWith('frontend_ready');
  } finally { vi.useRealTimers(); }
});
it('does not show an unmounted surface', () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  const cancel = showAfterPaint();
  cancel();
  frames.shift()!(0);
  frames.shift()!(1);
  vi.advanceTimersByTime(1000);
  vi.useRealTimers();
  expect(invoke).not.toHaveBeenCalled();
});
it('also waits for the local fonts before scheduling paint', async () => {
  let ready!: () => void;
  Object.defineProperty(document, 'fonts', {value: {ready: new Promise<void>(resolve => { ready = resolve; })}, configurable: true});
  try {
    showAfterPaint();
    expect(frames).toHaveLength(0);
    ready(); await Promise.resolve();
    expect(frames).toHaveLength(1);
    frames.shift()!(0); frames.shift()!(1);
    expect(invoke).toHaveBeenCalledExactlyOnceWith('frontend_ready');
  } finally { delete (document as unknown as Record<string, unknown>).fonts; }
});
