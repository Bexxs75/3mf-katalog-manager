import { useCallback, useEffect, useRef, useState } from 'react';
import { useT } from '../i18n/LanguageContext';
import { ErrorText } from '../diagnostics/ErrorText';
import { toAppError, type AppError } from '../lib/errors';
import { getAiStatus, onAiChanged, setAiEnabled, setAiPreview, type AiPreviewMode, type AiStatus } from '../lib/api/splitter';
import { ToggleSwitch } from './ToggleSwitch';

const BUTTON = 'h-7 rounded-[3px] border border-[var(--line-strong)] bg-transparent px-3 text-small text-[var(--ink-2)] cursor-pointer hover:border-[var(--accent)] hover:text-[var(--accent)] disabled:opacity-50 disabled:cursor-not-allowed';

/**
 * The line an MCP client needs to start the bridge program; JSON.stringify keeps odd characters in the paths safe.
 * `program` is the stable copy the app provided; without it the bare name stays (the program must be in the PATH).
 */
export const mcpClientConfig = (bridgeDir: string, program: string | null = null) =>
  JSON.stringify({ mcpServers: { 'mf-katalog-splitter': { command: program ?? 'mf-splitter-mcp', args: ['--bridge-dir', bridgeDir] } } });

export type DesktopPlatform = 'macos' | 'windows' | 'linux';

/** The config file of Claude Desktop (shown with the shell's shorthand for the home / app-data folder). */
export const claudeDesktopConfigPath = (platform: DesktopPlatform) =>
  platform === 'macos' ? '~/Library/Application Support/Claude/claude_desktop_config.json'
    : platform === 'windows' ? '%APPDATA%\\Claude\\claude_desktop_config.json'
    : '~/.config/Claude/claude_desktop_config.json';

/** The entry for `mcpServers` in Claude Desktop's config file, formatted for reading; no token (the bridge reads its own). */
export const claudeDesktopConfigSnippet = (bridgeDir: string, program: string | null = null) =>
  JSON.stringify(JSON.parse(mcpClientConfig(bridgeDir, program)), null, 2);

/** The table for `~/.codex/config.toml`, which the ChatGPT desktop app shares with Codex; no token. JSON strings are valid TOML strings. */
export const chatgptConfigSnippet = (bridgeDir: string, program: string | null = null) =>
  `[mcp_servers.mf-katalog-splitter]\ncommand = ${JSON.stringify(program ?? 'mf-splitter-mcp')}\nargs = ${JSON.stringify(['--bridge-dir', bridgeDir]).replace(',', ', ')}`;

export const CHATGPT_CONFIG_PATH = '~/.codex/config.toml';

const detectPlatform = (): DesktopPlatform => {
  const text = typeof navigator === 'undefined' ? '' : `${navigator.userAgent} ${navigator.platform ?? ''}`;
  return /Win/i.test(text) ? 'windows' : /Mac/i.test(text) ? 'macos' : 'linux';
};

const CONSENT_KEY = '3mf-katalog-ai-consent';
const hasConsent = () => { try { return localStorage.getItem(CONSENT_KEY) === '1'; } catch { return false; } };
const giveConsent = () => { try { localStorage.setItem(CONSENT_KEY, '1'); } catch { /* The next first start asks again. */ } };

type GuideTab = 'claude' | 'chatgpt' | 'other';
const PREVIEW_MODES: { mode: AiPreviewMode; label: 'aiPreviewOff' | 'aiPreviewSession' | 'aiPreviewAlways' }[] = [
  { mode: 'off', label: 'aiPreviewOff' }, { mode: 'session', label: 'aiPreviewSession' }, { mode: 'always', label: 'aiPreviewAlways' },
];

/**
 * Settings block "AI access (MCP)" (desktop only). The state lives in the backend: the switch is remembered there and
 * the channel opens again at the next start (with a new token); the first activation asks for consent.
 */
export function AiAccessSettings() {
  const t = useT();
  const [status, setStatus] = useState<AiStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [tab, setTab] = useState<GuideTab>('claude');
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

  const apply = async (action: () => Promise<AiStatus>) => {
    setBusy(true);
    setError(null);
    try {
      const next = await action();
      if (mounted.current) setStatus(next);
    } catch (e) { if (mounted.current) setError(toAppError(e)); } finally { if (mounted.current) setBusy(false); }
  };
  const toggle = (enabled: boolean) => {
    // The first activation needs the user's explicit consent; later ones (and switching off) do not.
    if (enabled && !hasConsent() && !status?.remembered) { setConfirming(true); return; }
    return apply(() => setAiEnabled(enabled));
  };
  const confirm = () => { giveConsent(); setConfirming(false); return apply(() => setAiEnabled(true)); };

  const running = !!status?.enabled;
  const unreachable = !!status && status.remembered && !status.enabled;
  const program = status?.mcpProgram ?? null;
  const snippet = running && status.bridgeDir
    ? tab === 'chatgpt' ? chatgptConfigSnippet(status.bridgeDir, program) : claudeDesktopConfigSnippet(status.bridgeDir, program)
    : null;
  const copy = async () => {
    if (!snippet) return;
    try { await navigator.clipboard.writeText(snippet); setCopied(true); } catch { setCopied(false); }
  };
  const tabs: { id: GuideTab; label: 'aiGuideTabClaude' | 'aiGuideTabChatgpt' | 'aiGuideTabOther' }[] = [
    { id: 'claude', label: 'aiGuideTabClaude' }, { id: 'chatgpt', label: 'aiGuideTabChatgpt' }, { id: 'other', label: 'aiGuideTabOther' },
  ];

  return <div className="flex flex-col gap-3" data-testid="ai-access">
    <p id="ai-access-consent" className="text-small text-[var(--ink-2)]">{t('aiAccessConsent')}</p>
    <div className="flex items-center gap-2 text-small">
      <ToggleSwitch label={t('aiAccessSwitch')} checked={running} busy={busy} disabled={!status || confirming} aria-describedby="ai-access-consent" onChange={toggle} />
      <span>{t('aiAccessSwitch')}</span>
    </div>
    {confirming && <div role="group" aria-label={t('aiAccessConfirmTitle')} className="flex flex-col gap-2 rounded-[3px] border border-[var(--line-strong)] p-3 text-small">
      <p className="m-0 font-semibold">{t('aiAccessConfirmTitle')}</p>
      <p className="m-0 text-[var(--ink-2)]">{t('aiAccessConfirmText')}</p>
      <div className="flex gap-2">
        <button type="button" className={BUTTON} onClick={confirm}>{t('aiAccessConfirmOn')}</button>
        <button type="button" className={BUTTON} onClick={() => setConfirming(false)}>{t('aiAccessConfirmCancel')}</button>
      </div>
    </div>}
    {running && status.remembered && <p role="note" className="m-0 rounded-[3px] border border-[var(--warn,#b58900)] bg-[color-mix(in_srgb,var(--warn,#b58900)_14%,transparent)] px-3 py-2 text-small">{t('aiAccessRememberedNotice')}</p>}
    {unreachable && <div role="alert" className="flex flex-col gap-1 rounded-[3px] border border-[var(--danger,#b3261e)] px-3 py-2 text-small">
      <p className="m-0 font-semibold">{t('aiAccessUnreachable')}</p>
      {status.startError && <ErrorText error={toAppError({ message: status.startError, expected: true })} />}
    </div>}
    {running && <p role="status" className="m-0 text-small text-[var(--ink-2)]">
      {status.connections > 0 ? t('aiAccessConnections').replace('{0}', String(status.connections)) : t('aiAccessNoConnection')}
    </p>}
    {status && <fieldset className="m-0 flex flex-col gap-1 border-0 p-0" disabled={busy}>
      <legend className="p-0 text-small font-semibold">{t('aiPreviewLegend')}</legend>
      <div className="flex flex-wrap gap-3 text-small">
        {PREVIEW_MODES.map(({ mode, label }) => <label key={mode} className="flex items-center gap-1">
          <input type="radio" name="ai-preview" checked={status.previewMode === mode} onChange={() => { void apply(() => setAiPreview(mode)); }} />
          {t(label)}
        </label>)}
      </div>
      <p className="m-0 text-caption text-[var(--ink-2)]">{t('aiPreviewHint')}</p>
    </fieldset>}
    {running && <section className="flex flex-col gap-2" aria-label={t('aiGuideTitle')}>
      <h4 className="m-0 text-small font-semibold">{t('aiGuideTitle')}</h4>
      <div role="tablist" aria-label={t('aiGuideTitle')} className="flex gap-1">
        {tabs.map(({ id, label }) => <button key={id} type="button" role="tab" aria-selected={tab === id} className={`${BUTTON} ${tab === id ? 'border-[var(--accent)] text-[var(--accent)]' : ''}`}
          onClick={() => { setTab(id); setCopied(false); }}>{t(label)}</button>)}
      </div>
      <div role="tabpanel" className="flex flex-col gap-2 text-small">
        {tab === 'claude' && <>
          <p className="m-0">{t('aiGuideClaudeStep1').replace('{0}', claudeDesktopConfigPath(detectPlatform()))}</p>
          <p className="m-0">{t('aiGuideClaudeStep2')}</p>
          <p className="m-0">{t('aiGuideClaudeStep3')}</p>
        </>}
        {tab === 'chatgpt' && <>
          <p className="m-0">{t('aiGuideChatgptStep1')}</p>
          <p className="m-0">{t('aiGuideChatgptStep2').replace('{0}', CHATGPT_CONFIG_PATH)}</p>
          <p className="m-0 text-caption text-[var(--ink-2)]">{t('aiGuideChatgptNote')}</p>
        </>}
        {tab === 'other' && <p className="m-0">{t('aiGuideOther')}</p>}
        {snippet && <div className="flex items-start gap-2">
          <pre data-testid="ai-guide-snippet" tabIndex={0} aria-label={t('aiAccessConfigLabel')} className="m-0 min-w-0 flex-1 overflow-auto rounded-[3px] border border-[var(--line)] px-2 py-1 font-mono text-caption">{snippet}</pre>
          <button type="button" className={BUTTON} onClick={copy}>{t(copied ? 'aiAccessCopied' : 'aiAccessCopy')}</button>
        </div>}
        <p className="m-0 text-caption text-[var(--ink-2)]">{t(program ? 'aiAccessProgramNote' : 'aiAccessProgramMissing')}</p>
        <p className="m-0 text-caption text-[var(--ink-2)]">{t('aiGuideSafety')}</p>
      </div>
    </section>}
    {error && <div role="alert" className="text-small text-[var(--danger,#b3261e)]"><ErrorText error={error} /></div>}
  </div>;
}
