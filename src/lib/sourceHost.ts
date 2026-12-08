/**
 * Short display text for a source link: the host without a leading "www.".
 * Returns null when the value is not a parseable http(s) URL (callers then
 * fall back to the raw text).
 */
export function sourceHost(url: string | null | undefined): string | null {
  if (!url) return null;
  try {
    const u = new URL(url);
    if (u.protocol !== 'http:' && u.protocol !== 'https:') return null;
    // Strip "www." only when a real domain remains ("www.com" stays as it is).
    const host = u.host.replace(/^www\.(?=[^.]+\.)/i, '');
    return host || null;
  } catch {
    return null;
  }
}
