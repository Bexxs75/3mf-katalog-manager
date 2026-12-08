import { afterEach, describe, expect, it, vi } from 'vitest';
import { INCLUDE_SUBFOLDERS_KEY, loadIncludeSubfolders, saveIncludeSubfolders } from './subfolderPreference';

afterEach(() => { vi.restoreAllMocks(); localStorage.clear(); });

describe('include subfolders preference', () => {
  it('is on until the user turns it off', () => {
    expect(loadIncludeSubfolders()).toBe(true);
  });
  it('remembers both choices under the shared key', () => {
    saveIncludeSubfolders(false);
    expect(localStorage.getItem(INCLUDE_SUBFOLDERS_KEY)).toBe('false');
    expect(loadIncludeSubfolders()).toBe(false);
    saveIncludeSubfolders(true);
    expect(loadIncludeSubfolders()).toBe(true);
  });
  it('reads an unknown value as the default', () => {
    localStorage.setItem(INCLUDE_SUBFOLDERS_KEY, 'maybe');
    expect(loadIncludeSubfolders()).toBe(true);
  });
  it('works without readable or writable storage', () => {
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => { throw new Error('blocked'); });
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => { throw new Error('blocked'); });
    expect(loadIncludeSubfolders()).toBe(true);
    expect(() => saveIncludeSubfolders(false)).not.toThrow();
  });
});
