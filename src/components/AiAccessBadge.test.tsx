import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics } from '../test/renderWithDiagnostics';
import { AiAccessContext } from '../hooks/AiAccessContext';
import { AiAccessBadge } from './AiAccessBadge';
import { de } from '../i18n/de';
import type { AiStatus } from '../lib/api/splitter';

const status = (over: Partial<AiStatus> = {}): AiStatus => ({
  enabled: true, connections: 1, bridgeDir: '/b', mcpProgram: '/p', modelOffered: false, remembered: true, previewMode: 'off', startError: null, ...over,
});
const show = (s: AiStatus | null, onOpen = vi.fn()) => {
  localStorage.setItem('3mf-katalog-language', 'de');
  render(<LanguageProviderWithDiagnostics><AiAccessContext.Provider value={{ status: s, active: !!s?.enabled }}><AiAccessBadge onOpen={onOpen} /></AiAccessContext.Provider></LanguageProviderWithDiagnostics>);
  return onOpen;
};
afterEach(() => { vi.unstubAllEnvs(); });

describe('AiAccessBadge', () => {
  it('is invisible while the access is off', () => {
    show(status({ enabled: false }));
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('shows text with the number of connections and opens the settings on click', () => {
    const open = show(status({ connections: 2 }));
    const badge = screen.getByRole('button', { name: new RegExp(de.aiBadgeActive.replace('{0}', '2')) });
    expect(badge).toHaveTextContent('2');
    expect(badge).not.toHaveTextContent(de.aiBadgePreview);
    fireEvent.click(badge);
    expect(open).toHaveBeenCalledTimes(1);
  });

  it.each(['session', 'always'] as const)('adds the preview note for the "%s" stage', mode => {
    show(status({ previewMode: mode }));
    expect(screen.getByRole('button')).toHaveTextContent(de.aiBadgePreview);
  });

  it('is never visible in the web build', () => {
    vi.stubEnv('VITE_TARGET', 'web');
    show(status());
    expect(screen.queryByRole('button')).toBeNull();
  });
});
