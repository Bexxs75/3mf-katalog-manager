import { describe, expect, it } from 'vitest';
import { sourceHost } from './sourceHost';

describe('sourceHost', () => {
  it('returns the host of a normal URL', () => {
    expect(sourceHost('https://makerworld.com/de/models/1234')).toBe('makerworld.com');
  });
  it('strips a leading www.', () => {
    expect(sourceHost('https://www.thingiverse.com/thing:1')).toBe('thingiverse.com');
  });
  it('keeps www. when nothing else is left of the domain', () => {
    expect(sourceHost('https://www.com/x')).toBe('www.com');
    expect(sourceHost('https://WWW.Example.org/x')).toBe('example.org');
  });
  it('never shows credentials', () => {
    expect(sourceHost('https://user:secret@www.example.org:8443/x')).toBe('example.org:8443');
  });
  it('keeps the port', () => {
    expect(sourceHost('http://localhost:8080/x')).toBe('localhost:8080');
  });
  it('handles IPv6 hosts', () => {
    expect(sourceHost('http://[::1]:3000/a')).toBe('[::1]:3000');
  });
  it('returns null for invalid, unsafe or empty values', () => {
    expect(sourceHost('https://')).toBeNull();
    expect(sourceHost('javascript:alert(1)')).toBeNull();
    expect(sourceHost('not a url')).toBeNull();
    expect(sourceHost('')).toBeNull();
    expect(sourceHost(null)).toBeNull();
  });
  it('shortens a very long URL to its host', () => {
    const long = 'https://www.example.org/' + 'a/'.repeat(500) + '?q=' + 'x'.repeat(2000);
    expect(sourceHost(long)).toBe('example.org');
  });
});
