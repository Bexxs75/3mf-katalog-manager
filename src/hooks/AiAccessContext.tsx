import { createContext, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { getAiStatus, onAiChanged, type AiStatus } from '../lib/api/splitter';

export interface AiAccessValue {
  status: AiStatus | null;
  /** The channel runs right now (never in the web build, never merely "remembered"). */
  active: boolean;
}

const inactive: AiAccessValue = { status: null, active: false };

export const AiAccessContext = createContext<AiAccessValue>(inactive);

export const useAiAccess = () => useContext(AiAccessContext);

/** Keeps the AI access status of the app for the badge, the catalog entry and the splitter hint. Desktop only. */
export function AiAccessProvider({ children }: { children: ReactNode }) {
  const web = import.meta.env.VITE_TARGET === 'web';
  const [status, setStatus] = useState<AiStatus | null>(null);
  const mounted = useRef(true);

  useEffect(() => {
    if (web) return;
    mounted.current = true;
    const reload = async () => {
      try {
        const next = await getAiStatus();
        if (mounted.current && next) setStatus(next);
      } catch { /* Without a readable status the AI features simply stay hidden. */ }
    };
    void reload();
    let stop: (() => void) | undefined;
    let gone = false;
    void (async () => {
      try {
        const un = await onAiChanged(() => { void reload(); });
        if (gone) un?.(); else stop = un;
      } catch { /* No event bus: the status refreshes at the next start. */ }
    })();
    return () => { mounted.current = false; gone = true; stop?.(); };
  }, [web]);

  const value = useMemo<AiAccessValue>(() => web ? inactive : { status, active: !!status?.enabled }, [web, status]);
  return <AiAccessContext.Provider value={value}>{children}</AiAccessContext.Provider>;
}
