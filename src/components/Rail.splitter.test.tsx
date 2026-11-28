import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { RuntimeEnvironmentProvider } from '../hooks/useRuntimeEnvironment';
import { de } from '../i18n/de';
import { Rail } from './Rail';

beforeEach(() => localStorage.setItem('3mf-katalog-language', 'de'));

function renderRail(extra: Partial<Parameters<typeof Rail>[0]> = {}) {
  const props = { mainView: 'catalog' as const, trashCount: 0, onMainViewChange: vi.fn(), settingsOpen: false, onSettingsOpenChange: vi.fn(), ...extra };
  render(<LanguageProvider><RuntimeEnvironmentProvider value={{ container: false }}><Rail {...props} /></RuntimeEnvironmentProvider></LanguageProvider>);
  return props;
}

describe('Rail splitter entry', () => {
  it('shows "Modell-Splitter" below the Printer Manager on the desktop and switches the view', () => {
    const props = renderRail({ splitterEnabled: true });
    const names = screen.getAllByRole('button').map(b => b.getAttribute('aria-label'));
    expect(names.indexOf(de.railSplitter)).toBe(names.indexOf(de.railPrinters) + 1);
    const button = screen.getByRole('button', { name: de.railSplitter });
    expect(button).toHaveAttribute('title', de.railSplitter);
    fireEvent.click(button);
    expect(props.onMainViewChange).toHaveBeenCalledExactlyOnceWith('splitter');
  });

  it('marks the entry active while the splitter area is open', () => {
    renderRail({ splitterEnabled: true, mainView: 'splitter' });
    expect(screen.getByRole('button', { name: de.railSplitter })).toHaveClass('text-[var(--accent)]');
  });

  it('has no entry where the splitter is not offered (web build)', () => {
    renderRail();
    expect(screen.queryByRole('button', { name: de.railSplitter })).toBeNull();
  });
});
