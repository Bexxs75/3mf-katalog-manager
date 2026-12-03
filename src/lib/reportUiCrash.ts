import { getSnapshot } from './webSession';

/** Same limits as the server (`ui_crash.rs`): a packet over 4 KB would be refused, 5 per minute allowed. */
const MAX_BYTES = 3900;
const MAX_PER_MINUTE = 5;
const sent: number[] = [];
let lastText = '';

const byteLength = (s: string) => new TextEncoder().encode(s).length;

/**
 * Web build only: tells the server that the UI crashed, so the error reaches the server log
 * (the browser has no log file). Only message and stack are sent, cut to a small packet,
 * at most five per minute and never the same text twice in a row. Never throws.
 */
export function reportUiCrash(error: Error): void {
  try {
    const text = `${error.message}\n${error.stack ?? ''}`;
    const now = Date.now();
    while (sent.length && now - sent[0] >= 60_000) sent.shift();
    if (text === lastText || sent.length >= MAX_PER_MINUTE) return;
    lastText = text;
    sent.push(now);
    let message = String(error.message ?? '').slice(0, 300);
    let stack = String(error.stack ?? '').slice(0, 1500);
    while (byteLength(JSON.stringify({ message, stack })) > MAX_BYTES && (stack.length || message.length)) {
      if (stack.length) stack = stack.slice(0, Math.floor(stack.length / 2));
      else message = message.slice(0, Math.floor(message.length / 2));
    }
    void fetch('/api/ui-crash', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-CSRF-Token': getSnapshot().csrfToken ?? '' },
      body: JSON.stringify({ message, stack }),
      keepalive: true,
    }).catch(() => {});
  } catch {
    /* Reporting must never make the crash worse. */
  }
}

/** For tests: forget the throttle state. */
export function resetUiCrashReports(): void {
  sent.length = 0;
  lastText = '';
}
