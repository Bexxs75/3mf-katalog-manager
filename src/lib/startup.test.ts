import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { FONTS_WAIT_MS, PAINT_FALLBACK_MS, showAfterPaint } from './startup';
import { info } from './logger';
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn().mockResolvedValue(undefined) }));
vi.mock('./logger', () => ({ info: vi.fn().mockResolvedValue(undefined) }));
let frames: FrameRequestCallback[];
beforeEach(() => {
  frames = [];
  Object.defineProperty(window, '__TAURI_INTERNALS__', {value: {}, configurable: true});
  vi.stubGlobal('requestAnimationFrame', vi.fn(callback => { frames.push(callback); return frames.length; }));
  vi.stubGlobal('cancelAnimationFrame', vi.fn());
  vi.mocked(invoke).mockClear();
  vi.mocked(info).mockClear();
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
  const cancel = showAfterPaint();
  try {
    expect(frames).toHaveLength(0);
    ready(); await Promise.resolve();
    expect(frames).toHaveLength(1);
    frames.shift()!(0); frames.shift()!(1);
    expect(invoke).toHaveBeenCalledExactlyOnceWith('frontend_ready');
  } finally { cancel(); delete (document as unknown as Record<string, unknown>).fonts; }
});
it('still shows a hidden window whose fonts never settle, and only once (refs #199)', () => {
  Object.defineProperty(document, 'fonts', {value: {ready: new Promise<void>(() => {})}, configurable: true});
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    showAfterPaint('settings_window_ready');
    vi.advanceTimersByTime(FONTS_WAIT_MS - 1);
    expect(frames).toHaveLength(0);
    vi.advanceTimersByTime(1);
    expect(frames).toHaveLength(1);
    // No frame runs in the hidden window either: the paint timer still signals.
    vi.advanceTimersByTime(PAINT_FALLBACK_MS);
    expect(invoke).toHaveBeenCalledExactlyOnceWith('settings_window_ready');
    expect(info).toHaveBeenCalledExactlyOnceWith(expect.stringMatching(/^\[startup\] settings_window_ready \d+ ms after mount \(fonts: timer, signal: paint timer\)$/));
    vi.advanceTimersByTime(FONTS_WAIT_MS * 4);
    expect(invoke).toHaveBeenCalledTimes(1);
  } finally { vi.useRealTimers(); delete (document as unknown as Record<string, unknown>).fonts; }
});
it('schedules paint once when the fonts settle after the fonts timer', async () => {
  let ready!: () => void;
  Object.defineProperty(document, 'fonts', {value: {ready: new Promise<void>(resolve => { ready = resolve; })}, configurable: true});
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    showAfterPaint();
    vi.advanceTimersByTime(FONTS_WAIT_MS);
    expect(frames).toHaveLength(1);
    ready(); await Promise.resolve();
    expect(frames).toHaveLength(1);
    frames.shift()!(0); frames.shift()!(1);
    vi.advanceTimersByTime(PAINT_FALLBACK_MS * 2);
    expect(invoke).toHaveBeenCalledExactlyOnceWith('frontend_ready');
  } finally { vi.useRealTimers(); delete (document as unknown as Record<string, unknown>).fonts; }
});
