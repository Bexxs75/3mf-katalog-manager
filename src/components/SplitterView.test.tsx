import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { resetAddonStatusForTests } from '../hooks/useAddonStatus';
import { de } from '../i18n/de';
import * as api from '../lib/api/addons';
import type { AddonStatus } from '../lib/api/addons';
import type { ModelFile } from '../types';
import { SplitterView } from './SplitterView';
import { SplitModelButton } from './SplitModelButton';
import { SplitterNavigationContext } from '../hooks/SplitterNavigationContext';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));
vi.mock('../lib/api/addons', async importOriginal => ({
  ...(await importOriginal<typeof import('../lib/api/addons')>()),
  getAddonStatus: vi.fn(),
}));
// The content itself is covered by the dialog tests; here only what the area hands over matters.
vi.mock('./SplitterWorkspace', () => ({
  SplitterWorkspace: ({ fileId, modelName, shell }: { fileId: string; modelName: string; shell: (p: { body: React.ReactNode; footer: React.ReactNode; busy: boolean }) => React.ReactNode }) =>
    <div data-testid="workspace" data-file={fileId}>{shell({ body: <p>{modelName}</p>, footer: <span>footer</span>, busy: false })}</div>,
}));

const status = (patch: Partial<AddonStatus> = {}): AddonStatus => ({
  available: true, state: 'installed', installedVersion: '0.20.0', appVersion: '0.20.0', sizeBytes: 1, installing: false, ...patch,
});
const model = (id: string, name: string, fileType = '3mf') => ({ id, name, fileType } as ModelFile);
const models = [model('1', 'Turm.3mf'), model('2', 'Anker.stl', 'stl'), model('3', 'Plan.gcode', 'gcode')];

function renderView(props: Partial<Parameters<typeof SplitterView>[0]> = {}) {
  const onGoToAddons = vi.fn();
  render(<LanguageProvider><SplitterView models={models} onGoToAddons={onGoToAddons} {...props} /></LanguageProvider>);
  return { onGoToAddons };
}

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  resetAddonStatusForTests();
  vi.mocked(api.getAddonStatus).mockReset().mockResolvedValue(status());
});

describe('SplitterView', () => {
  it('(c) without a model shows what the splitter can do and lists only 3MF/STL models', async () => {
    renderView();
    expect(await screen.findByRole('heading', { name: de.splitterAreaEmptyTitle })).toBeInTheDocument();
    expect(screen.getByText(de.splitterAreaEmptyText)).toBeInTheDocument();
    expect(screen.queryByTestId('workspace')).toBeNull();
    expect(screen.getByRole('button', { name: 'Turm' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Anker' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Plan/ })).toBeNull();
  });

  it('filters the model list by the search text', async () => {
    renderView();
    fireEvent.change(await screen.findByRole('searchbox', { name: de.splitterAreaSearch }), { target: { value: 'ank' } });
    expect(screen.queryByRole('button', { name: 'Turm' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Anker' })).toBeInTheDocument();
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'zzz' } });
    expect(screen.getByText(de.splitterAreaNoModels)).toBeInTheDocument();
  });

  it('(a) opens the splitter content for the chosen model once the add-on is ready', async () => {
    renderView();
    const item = await screen.findByRole('button', { name: 'Anker' });
    await waitFor(() => expect(api.getAddonStatus).toHaveBeenCalled());
    fireEvent.click(item);
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '2');
    expect(item).toHaveAttribute('aria-pressed', 'true');
    expect(screen.queryByText(de.splitterAreaUnavailableTitle)).toBeNull();
  });

  it('preselects the model handed over by the "Modell teilen" button', async () => {
    renderView({ initialModel: { id: '1', name: 'Turm.3mf' } });
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '1');
    expect(screen.getByRole('button', { name: 'Turm' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('(b) stays visible without the add-on: message, retry, add-on link, tools greyed out', async () => {
    vi.mocked(api.getAddonStatus).mockResolvedValue(status({ state: 'notInstalled', installedVersion: null }));
    const { onGoToAddons } = renderView({ initialModel: { id: '1', name: 'Turm.3mf' } });
    expect(await screen.findByText(de.splitterAreaUnavailableTitle)).toBeInTheDocument();
    expect(screen.queryByTestId('workspace')).toBeNull();
    for (const label of [de.splitToolPlane, de.splitToolColor, de.splitToolFit, de.splitToolConnectors]) {
      expect(screen.getByRole('button', { name: new RegExp(label) })).toBeDisabled();
    }
    fireEvent.click(screen.getByRole('button', { name: de.splitterGoToAddons }));
    expect(onGoToAddons).toHaveBeenCalledTimes(1);

    vi.mocked(api.getAddonStatus).mockResolvedValue(status());
    fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '1');
    expect(screen.queryByText(de.splitterAreaUnavailableTitle)).toBeNull();
  });
});

describe('SplitModelButton', () => {
  const renderButton = (fileType: string | undefined, open?: (m: { id: string; name: string }) => void) =>
    render(<LanguageProvider><SplitterNavigationContext.Provider value={open}>
      <SplitModelButton model={{ id: '9', name: 'Turm.3mf', fileType }} className="x" />
    </SplitterNavigationContext.Provider></LanguageProvider>);

  it('opens the area with this model', () => {
    const open = vi.fn();
    renderButton('3mf', open);
    fireEvent.click(screen.getByRole('button', { name: de.splitTitle }));
    expect(open).toHaveBeenCalledExactlyOnceWith({ id: '9', name: 'Turm.3mf' });
  });

  it('is absent without a splitter area (web) and for files the splitter cannot read', () => {
    renderButton('3mf');
    expect(screen.queryByRole('button')).toBeNull();
  });
  it('is absent for gcode', () => {
    renderButton('gcode', vi.fn());
    expect(screen.queryByRole('button')).toBeNull();
  });
});
