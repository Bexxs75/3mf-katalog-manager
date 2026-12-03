import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest';
import { reportUiCrash, resetUiCrashReports } from './reportUiCrash';

describe('reportUiCrash', () => {
  const fetchMock = vi.fn(() => Promise.resolve(new Response(null, { status: 204 })));
  beforeEach(() => { resetUiCrashReports(); fetchMock.mockClear(); vi.stubGlobal('fetch', fetchMock); });
  afterEach(() => vi.unstubAllGlobals());

  it('posts only message and stack, as a packet under 4 KB', () => {
    const e = new Error('boom'.repeat(500));
    e.stack = 'Error: boom\n' + 'at x (http://h/a.js:1:1)\n'.repeat(500);
    reportUiCrash(e);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe('/api/ui-crash');
    expect(init.method).toBe('POST');
    const body = String(init.body);
    expect(Object.keys(JSON.parse(body)).sort()).toEqual(['message', 'stack']);
    expect(new TextEncoder().encode(body).length).toBeLessThan(4096);
  });

  it('stays under the limit for multi-byte text', () => {
    const e = new Error('ü'.repeat(2000));
    e.stack = '漢'.repeat(3000);
    reportUiCrash(e);
    const init = (fetchMock.mock.calls[0] as unknown as [string, RequestInit])[1];
    expect(new TextEncoder().encode(String(init.body)).length).toBeLessThan(4096);
  });

  it('sends at most five different reports per minute and no repeat of the same text', () => {
    for (let i = 0; i < 12; i++) reportUiCrash(new Error(`e${i}`));
    expect(fetchMock).toHaveBeenCalledTimes(5);
    resetUiCrashReports();
    fetchMock.mockClear();
    const same = new Error('same');
    reportUiCrash(same);
    reportUiCrash(same);
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it('never throws, even when the network call fails', () => {
    fetchMock.mockImplementationOnce(() => Promise.reject(new Error('offline')));
    expect(() => reportUiCrash(new Error('x'))).not.toThrow();
    vi.stubGlobal('fetch', () => { throw new Error('sync'); });
    expect(() => reportUiCrash(new Error('y'))).not.toThrow();
  });
});
