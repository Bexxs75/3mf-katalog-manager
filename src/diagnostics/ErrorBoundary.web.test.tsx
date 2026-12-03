import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
import { render, screen } from '@testing-library/react';
import { error as logError } from '@tauri-apps/plugin-log';
import { LanguageProvider } from '../i18n/LanguageContext';
import { DiagnosticsProvider } from './DiagnosticsContext';
import { ErrorBoundary, CrashFallback } from './ErrorBoundary';

const report = vi.hoisted(() => vi.fn());
vi.mock('../lib/reportUiCrash', () => ({ reportUiCrash: report }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));

function Boom(): never {
  throw new Error('kaboom');
}

describe('ErrorBoundary in the web build', () => {
  let consoleError: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    localStorage.setItem('3mf-katalog-language', 'de');
    consoleError = vi.spyOn(console, 'error').mockImplementation(() => {});
  });
  afterEach(() => consoleError.mockRestore());

  it('writes the error to the browser console and points to it', () => {
    render(
      <LanguageProvider>
        <DiagnosticsProvider>
          <ErrorBoundary fallback={(reload) => <CrashFallback onReload={reload} />}>
            <Boom />
          </ErrorBoundary>
        </DiagnosticsProvider>
      </LanguageProvider>,
    );
    expect(consoleError).toHaveBeenCalledWith(expect.stringContaining('[ErrorBoundary] kaboom'));
    expect(logError).not.toHaveBeenCalled();
    expect(consoleError).toHaveBeenCalledWith(expect.stringMatching(/kaboom\n[\s\S]*Error: kaboom/));
    expect(report).toHaveBeenCalledWith(expect.objectContaining({ message: 'kaboom' }));
    expect(screen.getByText(/Browser-Konsole \(F12\)/)).toBeInTheDocument();
    expect(screen.queryByText('Der Fehler steht im Protokoll.')).toBeNull();
  });
});
