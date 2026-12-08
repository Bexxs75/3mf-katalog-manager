import { describe, expect, it } from 'vitest';
import { SIZE_THRESHOLD, answerPrefs, decideSize, sizeDiffers } from './settingsWindowSize';

const STANDARD = { width: 900, height: 640 };

describe('decideSize', () => {
  it('never stores and never asks, however far the size moved', () => {
    expect(decideSize('never', { width: 1400, height: 900 }, STANDARD)).toEqual({ kind: 'none' });
  });
  it.each([[908, 648], [892, 632], [900, 640], [908, 640]])('ignores a change of at most %i x %i (grabbing the edge)', (width, height) => {
    expect(decideSize('ask', { width, height }, STANDARD)).toEqual({ kind: 'none' });
    expect(decideSize('always', { width, height }, STANDARD)).toEqual({ kind: 'none' });
  });
  it('counts a change of more than the threshold in either direction', () => {
    expect(SIZE_THRESHOLD).toBe(8);
    expect(sizeDiffers({ width: 909, height: 640 }, STANDARD)).toBe(true);
    expect(sizeDiffers({ width: 900, height: 649 }, STANDARD)).toBe(true);
    expect(sizeDiffers({ width: 891, height: 640 }, STANDARD)).toBe(true);
  });
  it('asks with the new size and says larger or smaller', () => {
    expect(decideSize('ask', { width: 1000.4, height: 700 }, STANDARD)).toEqual({ kind: 'ask', size: { width: 1000, height: 700 }, direction: 'larger' });
    expect(decideSize('ask', { width: 700, height: 500 }, STANDARD)).toEqual({ kind: 'ask', size: { width: 700, height: 500 }, direction: 'smaller' });
  });
  it('stores silently in always mode', () => {
    expect(decideSize('always', { width: 1000, height: 700 }, STANDARD)).toEqual({ kind: 'save', size: { width: 1000, height: 700 } });
  });
});

describe('answerPrefs', () => {
  const size = { width: 1000, height: 700 };
  it('yes keeps the size, no forgets it', () => {
    expect(answerPrefs({ choice: 'yes', dontAsk: false }, size)).toEqual({ width: 1000, height: 700 });
    expect(answerPrefs({ choice: 'no', dontAsk: false }, size)).toEqual({ resetSize: true });
  });
  it('the tick turns the answer into the mode: always after yes, never after no', () => {
    expect(answerPrefs({ choice: 'yes', dontAsk: true }, size)).toEqual({ width: 1000, height: 700, mode: 'always' });
    expect(answerPrefs({ choice: 'no', dontAsk: true }, size)).toEqual({ resetSize: true, mode: 'never' });
  });
  it('Esc changes nothing and never touches the mode, even when the box is ticked', () => {
    expect(answerPrefs({ choice: 'dismiss', dontAsk: true }, size)).toBeNull();
    expect(answerPrefs({ choice: 'dismiss', dontAsk: false }, size)).toBeNull();
  });
});
