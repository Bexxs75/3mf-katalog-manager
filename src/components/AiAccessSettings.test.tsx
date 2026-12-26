import { fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '../lib/transport';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { es } from '../i18n/es';
import { fr } from '../i18n/fr';
import { show } from './splitter/testSupport';
import { AiAccessSettings, chatgptConfigSnippet, claudeDesktopConfigPath, claudeDesktopConfigSnippet, mcpClientConfig } from './AiAccessSettings';

vi.mock('../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('../lib/events', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));

const status = (over: Record<string, unknown> = {}) => ({
  enabled: true, connections: 0, bridgeDir: '/run/u/mcp', mcpProgram: '/home/u/mcp/mf-splitter-mcp', modelOffered: false,
  remembered: true, previewMode: 'off', startError: null, ...over,
});
const backend = (initial: Record<string, unknown>) => {
  let current = initial;
  vi.mocked(invoke).mockImplementation(async (command: string, args?: Record<string, unknown>) => {
    if (command === 'splitter_ai_status') return current;
    if (command === 'splitter_ai_set_enabled') { current = { ...current, enabled: args?.enabled, remembered: args?.enabled }; return current; }
    if (command === 'splitter_ai_set_preview') { current = { ...current, previewMode: args?.mode }; return current; }
    return undefined;
  });
};
const calls = (name: string) => vi.mocked(invoke).mock.calls.filter(c => c[0] === name);
// The switch is disabled until the status has been read and busy while saving; a click then does nothing.
const loadedSwitch = async () => {
  const toggle = await screen.findByRole('switch');
  await waitFor(() => { expect(toggle).toBeEnabled(); expect(toggle).not.toHaveAttribute('aria-busy'); });
  return toggle;
};
beforeEach(() => { vi.mocked(invoke).mockReset(); localStorage.clear(); });

describe('mcpClientConfig', () => {
  it('names the provided program by its stable path', () => {
    const cfg = JSON.parse(mcpClientConfig('/run/user/1/app/mcp', '/home/u/.local/share/app/mcp/mf-splitter-mcp'));
    expect(cfg.mcpServers['mf-katalog-splitter']).toEqual({
      command: '/home/u/.local/share/app/mcp/mf-splitter-mcp',
      args: ['--bridge-dir', '/run/user/1/app/mcp'],
    });
  });

  it('falls back to the bare program name when none was provided', () => {
    const cfg = JSON.parse(mcpClientConfig('/x'));
    expect(cfg.mcpServers['mf-katalog-splitter'].command).toBe('mf-splitter-mcp');
  });

  it('keeps odd characters in a path intact', () => {
    const program = 'C:\\Users\\Ann "Q"\\mcp\\mf-splitter-mcp.exe';
    expect(JSON.parse(mcpClientConfig('C:\\b', program)).mcpServers['mf-katalog-splitter'].command).toBe(program);
  });
});

describe('guide texts and pure functions', () => {
  it('names the Claude Desktop config file per platform', () => {
    expect(claudeDesktopConfigPath('macos')).toBe('~/Library/Application Support/Claude/claude_desktop_config.json');
    expect(claudeDesktopConfigPath('windows')).toBe('%APPDATA%\\Claude\\claude_desktop_config.json');
    expect(claudeDesktopConfigPath('linux')).toBe('~/.config/Claude/claude_desktop_config.json');
  });

  it('builds the Claude snippet with the real path and no token', () => {
    const text = claudeDesktopConfigSnippet('/run/u/mcp', '/home/u/mcp/mf-splitter-mcp');
    expect(JSON.parse(text)).toEqual(JSON.parse(mcpClientConfig('/run/u/mcp', '/home/u/mcp/mf-splitter-mcp')));
    expect(text).not.toMatch(/token/i);
  });

  it('builds a TOML table for the ChatGPT desktop app, escaping odd characters, without a token', () => {
    const text = chatgptConfigSnippet('C:\\run "x"', 'C:\\Users\\Ann\\mf-splitter-mcp.exe');
    expect(text).toBe('[mcp_servers.mf-katalog-splitter]\ncommand = "C:\\\\Users\\\\Ann\\\\mf-splitter-mcp.exe"\nargs = ["--bridge-dir", "C:\\\\run \\"x\\""]');
    expect(text).not.toMatch(/token/i);
    expect(chatgptConfigSnippet('/b', null)).toContain('command = "mf-splitter-mcp"');
  });

  it('has the guide and badge texts in every language', () => {
    for (const d of [de, en, es, fr]) {
      for (const key of ['aiBadgeActive', 'aiBadgePreview', 'aiPreviewOff', 'aiPreviewSession', 'aiPreviewAlways', 'aiGuideTabClaude', 'aiGuideTabChatgpt', 'aiGuideTabOther', 'aiAccessRememberedNotice', 'aiAccessUnreachable'] as const) {
        expect(d[key]).toBeTruthy();
      }
    }
  });
});

describe('AiAccessSettings', () => {
  it('writes the chosen preview stage to the app', async () => {
    backend(status());
    show(<AiAccessSettings />);
    fireEvent.click(await screen.findByRole('radio', { name: de.aiPreviewSession }));
    await waitFor(() => expect(calls('splitter_ai_set_preview')).toEqual([['splitter_ai_set_preview', { mode: 'session' }]]));
    await waitFor(() => expect(screen.getByRole('radio', { name: de.aiPreviewSession })).toBeChecked());
  });

  it('shows the start error of a remembered access that is not reachable', async () => {
    backend(status({ enabled: false, startError: 'splitterAiStartFailed' }));
    show(<AiAccessSettings />);
    expect(await screen.findByText(de.aiAccessUnreachable)).toBeInTheDocument();
    expect(await screen.findByText(de.errSplitterAiStartFailed)).toBeInTheDocument();
  });

  it('shows the permanent notice while the access runs and is remembered', async () => {
    backend(status());
    show(<AiAccessSettings />);
    expect(await screen.findByText(de.aiAccessRememberedNotice)).toBeInTheDocument();
  });

  it('asks for consent at the first activation only', async () => {
    backend(status({ enabled: false, remembered: false }));
    show(<AiAccessSettings />);
    fireEvent.click(await loadedSwitch());
    expect(calls('splitter_ai_set_enabled')).toHaveLength(0);
    fireEvent.click(await screen.findByRole('button', { name: de.aiAccessConfirmOn }));
    await waitFor(() => expect(calls('splitter_ai_set_enabled')).toEqual([['splitter_ai_set_enabled', { enabled: true }]]));
    // Off again, on again: the consent was given once.
    fireEvent.click(await loadedSwitch());
    await waitFor(() => expect(calls('splitter_ai_set_enabled')).toHaveLength(2));
    fireEvent.click(await loadedSwitch());
    await waitFor(() => expect(calls('splitter_ai_set_enabled')).toHaveLength(3));
    expect(screen.queryByRole('button', { name: de.aiAccessConfirmOn })).toBeNull();
  });

  it('does not switch on when the consent is declined', async () => {
    backend(status({ enabled: false, remembered: false }));
    show(<AiAccessSettings />);
    fireEvent.click(await loadedSwitch());
    fireEvent.click(await screen.findByRole('button', { name: de.aiAccessConfirmCancel }));
    expect(calls('splitter_ai_set_enabled')).toHaveLength(0);
  });

  it('shows the config path of this platform and copies a snippet without a token', async () => {
    const ua = vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (X11; Linux x86_64)');
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    backend(status());
    show(<AiAccessSettings />);
    expect(await screen.findByText(new RegExp('~/.config/Claude/claude_desktop_config.json'.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')))).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: de.aiAccessCopy }));
    await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1));
    const copied = String(writeText.mock.calls[0][0]);
    expect(copied).toContain('/home/u/mcp/mf-splitter-mcp');
    expect(copied).not.toMatch(/token/i);
    ua.mockRestore();
  });

  it('offers a tab for ChatGPT Desktop with a TOML snippet and one for other clients', async () => {
    backend(status());
    show(<AiAccessSettings />);
    fireEvent.click(await screen.findByRole('tab', { name: de.aiGuideTabChatgpt }));
    expect(screen.getByTestId('ai-guide-snippet')).toHaveTextContent('[mcp_servers.mf-katalog-splitter]');
    fireEvent.click(screen.getByRole('tab', { name: de.aiGuideTabOther }));
    expect(screen.getByTestId('ai-guide-snippet')).toHaveTextContent('--bridge-dir');
  });
});
