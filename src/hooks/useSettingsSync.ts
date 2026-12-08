import { useEffect, useRef } from 'react';
import { listen } from '../lib/events';
import { subscribeUiSettings } from '../lib/uiSettings';
import { SETTINGS_EVENTS, currentWindowLabel, isSettingsChange, type SettingsChange } from '../lib/settingsEvents';

/**
 * Keeps a hook's own state in step with a stored preference that the other window of the desktop app can change:
 * `apply` runs when the value `read` returns differs from the one seen last. A change of some other preference,
 * or a session choice that deliberately differs from the stored one, is left alone.
 */
export function useUiSettingsRefresh<T>(read: () => T, apply: (value: T) => void) {
  const latest = useRef({ read, apply });
  latest.current = { read, apply };
  const seen = useRef<{ value: T } | null>(null);
  if (seen.current === null) seen.current = { value: read() };
  useEffect(() => subscribeUiSettings(() => {
    const value = latest.current.read();
    if (Object.is(value, seen.current?.value)) return;
    seen.current = { value };
    latest.current.apply(value);
  }), []);
}

/**
 * Runs `handler` for a `settings-changed` event that the OTHER window sent (a setting kept by the backend, or
 * a stored preference). Does nothing in the browser build, which has one window only.
 */
export function useSettingsChanged(handler: (change: SettingsChange) => void) {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    Promise.resolve(listen(SETTINGS_EVENTS.changed, event => {
      if (isSettingsChange(event.payload) && event.payload.source !== currentWindowLabel()) latest.current(event.payload);
    })).then(fn => { if (alive) stop = fn; else fn?.(); })
      .catch(error => console.warn('[settings] listening for the other window failed:', error));
    return () => { alive = false; stop?.(); };
  }, []);
}
