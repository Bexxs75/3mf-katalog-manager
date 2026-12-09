import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { ContextMenu } from './ContextMenu';
import { resetAddonStatusForTests } from '../hooks/useAddonStatus';
import { de } from '../i18n/de';
import { AiAccessContext } from '../hooks/AiAccessContext';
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

function renderMenu(props: { fileIds?: string[]; withSplitter?: boolean; onOpenInSlicer?: () => void } = {}) {
  return render(
    <LanguageProvider>
      <ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={props.onOpenInSlicer ?? (() => {})} onDelete={() => {}}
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
  it('shows the entry', async () => {
    renderMenu();
    expect(await screen.findByRole('button', { name: de.splitterMenuSplit })).toBeInTheDocument();
  });

  it('does not depend on any add-on status', async () => {
    renderMenu();
    await screen.findByRole('button', { name: de.splitterMenuSplit });
    expect(api.getAddonStatus).not.toHaveBeenCalled();
  });

  it('has no entry for several files', async () => {
    renderMenu({ fileIds: ['1', '2'] });
    await screen.findByRole('button', { name: new RegExp(de.openInSlicer) });
    expect(screen.queryByText(de.splitterMenuSplit)).toBeNull();
  });

  it('opens a whole selection with one slicer action, named with the count', async () => {
    const onOpenInSlicer = vi.fn();
    renderMenu({ fileIds: ['1', '2', '3'], onOpenInSlicer });
    fireEvent.click(await screen.findByRole('button', { name: `${de.openInSlicer} (3 Modelle)` }));
    expect(onOpenInSlicer).toHaveBeenCalledTimes(1);
  });

  it('has no entry when the caller gives no opener', async () => {
    renderMenu({ withSplitter: false });
    await screen.findByRole('button', { name: de.openInSlicer });
    expect(screen.queryByText(de.splitterMenuSplit)).toBeNull();
  });
});

describe('ContextMenu "Mit KI im Splitter bearbeiten"', () => {
  const aiStatus = { enabled: true, connections: 0, bridgeDir: null, mcpProgram: null, modelOffered: false, remembered: true, previewMode: 'off' as const, startError: null };
  function renderAi(active: boolean, opener: (() => void) | undefined, fileIds?: string[]) {
    return render(<LanguageProvider><AiAccessContext.Provider value={{ status: active ? aiStatus : { ...aiStatus, enabled: false }, active }}>
      <ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}} onDelete={() => {}}
        inQueue={false} onToggleQueue={() => {}} printed={false} onTogglePrintStatus={() => {}}
        fileId="1" fileIds={fileIds} currentName="Cube.3mf" onRename={async () => {}}
        onOpenSplitter={() => {}} onOpenSplitterAi={opener} /></AiAccessContext.Provider></LanguageProvider>);
  }

  it('split_ai_entry_hidden_when_ai_access_off', async () => {
    renderAi(false, () => {});
    await screen.findByRole('button', { name: de.splitterMenuSplit });
    expect(screen.queryByText(de.splitterMenuSplitAi)).toBeNull();
  });

  it('is shown while the access runs and calls the opener', async () => {
    const opener = vi.fn();
    renderAi(true, opener);
    fireEvent.click(await screen.findByRole('button', { name: de.splitterMenuSplitAi }));
    expect(opener).toHaveBeenCalledTimes(1);
  });

  it('has no entry for several files or without an opener', async () => {
    renderAi(true, () => {}, ['1', '2']);
    await screen.findByRole('button', { name: new RegExp(de.openInSlicer) });
    expect(screen.queryByText(new RegExp(de.splitterMenuSplitAi))).toBeNull();
  });

  it('has no entry without an opener', async () => {
    renderAi(true, undefined);
    await screen.findByRole('button', { name: de.openInSlicer });
    expect(screen.queryByText(de.splitterMenuSplitAi)).toBeNull();
  });
});
