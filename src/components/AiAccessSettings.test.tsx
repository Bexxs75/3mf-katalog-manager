import { describe, expect, it } from 'vitest';
import { mcpClientConfig } from './AiAccessSettings';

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
