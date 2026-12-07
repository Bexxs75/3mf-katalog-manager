import { afterEach, describe, expect, it, vi } from 'vitest';
import { loadWhereOpen, saveWhereOpen } from './whereToSplitPreference';

afterEach(() => { vi.restoreAllMocks(); localStorage.clear(); });

describe('"Where to split?" open state', () => {
  it('has no choice until the user opens or closes the panel', () => {
    expect(loadWhereOpen()).toBeNull();
    localStorage.setItem('3mf-katalog-split-where-open', 'maybe');
    expect(loadWhereOpen()).toBeNull();
  });
  it('remembers both choices', () => {
    saveWhereOpen(true);
    expect(loadWhereOpen()).toBe(true);
    saveWhereOpen(false);
    expect(loadWhereOpen()).toBe(false);
  });
  it('works without readable or writable storage', () => {
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => { throw new Error('blocked'); });
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => { throw new Error('blocked'); });
    expect(loadWhereOpen()).toBeNull();
    expect(() => saveWhereOpen(true)).not.toThrow();
  });
});
