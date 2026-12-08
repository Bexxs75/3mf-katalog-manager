import { createContext, useContext, useEffect, useRef } from 'react';

/**
 * Counts the times the settings window was told that the other window changed a setting the backend keeps.
 * The panel stays mounted (drafts, focus and dialogs survive); what it shows is read again by the parts that
 * load it, each through `useOnSettingsRefresh`.
 */
export const SettingsRefreshContext = createContext(0);

/** Runs `refresh` after each such change, not at mount (the mount loads by itself). Keep `refresh` silent: no loading state. */
export function useOnSettingsRefresh(refresh: () => void) {
  const nonce = useContext(SettingsRefreshContext);
  const latest = useRef(refresh);
  latest.current = refresh;
  const seen = useRef(nonce);
  useEffect(() => {
    if (nonce === seen.current) return;
    seen.current = nonce;
    latest.current();
  }, [nonce]);
}
