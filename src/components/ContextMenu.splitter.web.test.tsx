import { render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { ContextMenu } from './ContextMenu';
import { de } from '../i18n/de';
import * as api from '../lib/api/addons';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));
vi.mock('../lib/api/addons', async importOriginal => ({
  ...(await importOriginal<typeof import('../lib/api/addons')>()),
  getAddonStatus: vi.fn(),
}));

it('has no "Teilen …" entry in the web build and never asks for the add-on status', () => {
  localStorage.setItem('3mf-katalog-language', 'de');
  render(<LanguageProvider><ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}} onDelete={() => {}}
    inQueue={false} onToggleQueue={() => {}} printed={false} onTogglePrintStatus={() => {}}
    fileId="1" currentName="Cube.3mf" onRename={async () => {}} onOpenSplitter={() => {}} /></LanguageProvider>);
  expect(screen.queryByText(de.splitterMenuSplit)).toBeNull();
  expect(api.getAddonStatus).not.toHaveBeenCalled();
});
