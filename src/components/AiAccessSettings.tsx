import { useCallback, useEffect, useRef, useState } from 'react';
import { useT } from '../i18n/LanguageContext';
import { ErrorText } from '../diagnostics/ErrorText';
import { toAppError, type AppError } from '../lib/errors';
import { getAiStatus, onAiChanged, setAiEnabled, type AiStatus } from '../lib/api/splitter';
import { ToggleSwitch } from './ToggleSwitch';

const BUTTON = 'h-7 rounded-[3px] border border-[var(--line-strong)] bg-transparent px-3 text-small text-[var(--ink-2)] cursor-pointer hover:border-[var(--accent)] hover:text-[var(--accent)] disabled:opacity-50 disabled:cursor-not-allowed';

/**
 * The line an MCP client needs to start the bridge program; JSON.stringify keeps odd characters in the paths safe.
 * `program` is the stable copy the app provided; without it the bare name stays (the program must be in the PATH).
 */
export const mcpClientConfig = (bridgeDir: string, program: string | null = null) =>
  JSON.stringify({ mcpServers: { 'mf-katalog-splitter': { command: program ?? 'mf-splitter-mcp', args: ['--bridge-dir', bridgeDir] } } });

/**
 * Settings block "AI access (MCP)" (desktop only). The state lives in the backend, never in local
 * storage: a restart always starts with the access off.
 */
export function AiAccessSettings() {
  const t = useT();
  const [status, setStatus] = useState<AiStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const mounted = useRef(true);

  const reload = useCallback(async () => {
    try {
      const next = await getAiStatus();
      if (mounted.current && next) setStatus(next);
    } catch { /* Reading the state is silent: the switch stays disabled and a toggle reports real errors. */ }
  }, []);

  useEffect(() => {
    mounted.current = true;
    void reload();
    let stop: (() => void) | undefined;
    let gone = false;
    // The listener may resolve after unmounting: stop it right away then.
    void (async () => {
      try {
        const un = await onAiChanged(() => { void reload(); });
        if (gone) un?.(); else stop = un;
      } catch { /* Without the event the status still refreshes on the next visit. */ }
    })();
    return () => { mounted.current = false; gone = true; stop?.(); };
  }, [reload]);

  const toggle = async (enabled: boolean) => {
    setBusy(true);
    setError(null);
    try {
      const next = await setAiEnabled(enabled);
      if (mounted.current) setStatus(next);
    } catch (e) { if (mounted.current) setError(toAppError(e)); } finally { if (mounted.current) setBusy(false); }
  };

  const config = status?.enabled && status.bridgeDir ? mcpClientConfig(status.bridgeDir, status.mcpProgram) : null;
  const copy = async () => {
    if (!config) return;
    try { await navigator.clipboard.writeText(config); setCopied(true); } catch { setCopied(false); }
  };

  return <div className="flex flex-col gap-3" data-testid="ai-access">
    <p id="ai-access-consent" className="text-small text-[var(--ink-2)]">{t('aiAccessConsent')}</p>
    <div className="flex items-center gap-2 text-small">
      <ToggleSwitch label={t('aiAccessSwitch')} checked={!!status?.enabled} busy={busy} disabled={!status} aria-describedby="ai-access-consent" onChange={toggle} />
      <span>{t('aiAccessSwitch')}</span>
    </div>
    {status?.enabled && <p role="status" className="m-0 text-small text-[var(--ink-2)]">
      {status.connections > 0 ? t('aiAccessConnections').replace('{0}', String(status.connections)) : t('aiAccessNoConnection')}
    </p>}
    {config && <div className="flex flex-col gap-1">
      <label htmlFor="ai-access-config" className="text-small font-semibold">{t('aiAccessConfigLabel')}</label>
      <div className="flex items-start gap-2">
        <input id="ai-access-config" readOnly value={config} onFocus={e => e.currentTarget.select()}
          className="min-w-0 flex-1 rounded-[3px] border border-[var(--line)] bg-transparent px-2 py-1 font-mono text-caption" />
        <button type="button" className={BUTTON} onClick={copy}>{t(copied ? 'aiAccessCopied' : 'aiAccessCopy')}</button>
      </div>
      <p className="m-0 text-caption text-[var(--ink-2)]">{t(status?.mcpProgram ? 'aiAccessProgramNote' : 'aiAccessProgramMissing')}</p>
    </div>}
    {error && <div role="alert" className="text-small text-[var(--danger,#b3261e)]"><ErrorText error={error} /></div>}
  </div>;
}
