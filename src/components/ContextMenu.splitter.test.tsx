import { render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { ContextMenu } from './ContextMenu';
import { resetAddonStatusForTests } from '../hooks/useAddonStatus';
import { de } from '../i18n/de';
import * as api from '../lib/api/addons';
import type { AddonStatus } from '../lib/api/addons';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));
vi.mock('../lib/api/addons', async importOriginal => ({
  ...(await importOriginal<typeof import('../lib/api/addons')>()),
  getAddonStatus: vi.fn(),
}));

const status = (patch: Partial<AddonStatus> = {}): AddonStatus => ({
  available: true, state: 'installed', installedVersion: '0.20.0', appVersion: '0.20.0', sizeBytes: 1, installing: false, ...patch,
});

function renderMenu(props: { fileIds?: string[]; withSplitter?: boolean } = {}) {
  return render(
    <LanguageProvider>
      <ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}} onDelete={() => {}}
        inQueue={false} onToggleQueue={() => {}} printed={false} onTogglePrintStatus={() => {}}
        fileId="1" fileIds={props.fileIds} currentName="Cube.3mf" onRename={async () => {}}
        onOpenSplitter={props.withSplitter === false ? undefined : () => {}} />
    </LanguageProvider>,
  );
}

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  resetAddonStatusForTests();
  vi.mocked(api.getAddonStatus).mockReset().mockResolvedValue(status());
});

describe('ContextMenu "Teilen …"', () => {
  it('shows the entry once the add-on is known to be installed', async () => {
    renderMenu();
    expect(await screen.findByRole('button', { name: de.splitterMenuSplit })).toBeInTheDocument();
  });

  it.each([
    ['not installed', status({ state: 'notInstalled', installedVersion: null })],
    ['needs an update', status({ state: 'updateAvailable' })],
    ['damaged', status({ state: 'broken' })],
    ['not available here', status({ available: false })],
  ])('has no entry when the add-on is %s', async (_name, value) => {
    vi.mocked(api.getAddonStatus).mockResolvedValue(value);
    renderMenu();
    await waitFor(() => expect(api.getAddonStatus).toHaveBeenCalled());
    await screen.findByRole('button', { name: de.openInSlicer });
    expect(screen.queryByText(de.splitterMenuSplit)).toBeNull();
  });

  it('has no entry for several files', async () => {
    renderMenu({ fileIds: ['1', '2'] });
    await waitFor(() => expect(api.getAddonStatus).toHaveBeenCalled());
    await screen.findByRole('button', { name: new RegExp(de.openInSlicer) });
    expect(screen.queryByText(de.splitterMenuSplit)).toBeNull();
  });

  it('has no entry when the caller gives no opener', async () => {
    renderMenu({ withSplitter: false });
    await waitFor(() => expect(api.getAddonStatus).toHaveBeenCalled());
    await screen.findByRole('button', { name: de.openInSlicer });
    expect(screen.queryByText(de.splitterMenuSplit)).toBeNull();
  });
});
