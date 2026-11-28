import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { de } from '../i18n/de';
import type { ModelFile } from '../types';
import { SplitterView } from './SplitterView';
import { SplitModelButton } from './SplitModelButton';
import { SplitterNavigationContext } from '../hooks/SplitterNavigationContext';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));
// The content itself is covered by the dialog tests; here only what the area hands over matters.
vi.mock('./SplitterWorkspace', () => ({
  SplitterWorkspace: ({ fileId, modelName, shell, areaMode }: { fileId: string; modelName: string; areaMode?: boolean; shell: (p: { body: React.ReactNode; footer: React.ReactNode; busy: boolean }) => React.ReactNode }) =>
    <div data-testid="workspace" data-file={fileId} data-area={String(!!areaMode)}>{shell({ body: <p>{modelName}</p>, footer: <span>footer</span>, busy: false })}</div>,
}));

const model = (id: string, name: string, fileType = '3mf') => ({ id, name, fileType } as ModelFile);
const models = [model('1', 'Turm.3mf'), model('2', 'Anker.stl', 'stl'), model('3', 'Plan.gcode', 'gcode')];

function renderView(props: Partial<Parameters<typeof SplitterView>[0]> = {}) {
  render(<LanguageProvider><SplitterView models={models} {...props} /></LanguageProvider>);
}

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
});

describe('SplitterView', () => {
  it('(c) without a model shows what the splitter can do and lists only 3MF/STL models', async () => {
    renderView();
    expect(await screen.findByRole('heading', { name: de.splitterAreaEmptyTitle })).toBeInTheDocument();
    expect(screen.getByText(de.splitterAreaEmptyText)).toBeInTheDocument();
    expect(screen.queryByTestId('workspace')).toBeNull();
    expect(screen.getByRole('button', { name: 'Turm.3mf' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Anker.stl' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Plan/ })).toBeNull();
  });

  it('filters the model list by the search text', async () => {
    renderView();
    fireEvent.change(await screen.findByRole('searchbox', { name: de.splitterAreaSearch }), { target: { value: 'ank' } });
    expect(screen.queryByRole('button', { name: 'Turm.3mf' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Anker.stl' })).toBeInTheDocument();
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'zzz' } });
    expect(screen.getByText(de.splitterAreaNoModels)).toBeInTheDocument();
  });

  it('(a) opens the splitter content for the chosen model without any add-on check', async () => {
    renderView();
    const item = await screen.findByRole('button', { name: 'Anker.stl' });
    fireEvent.click(item);
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '2');
    expect(item).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-area', 'true');
  });

  it('preselects the model handed over by the "Modell teilen" button', async () => {
    renderView({ initialModel: { id: '1', name: 'Turm.3mf' } });
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '1');
    expect(screen.getByRole('button', { name: 'Turm.3mf' })).toHaveAttribute('aria-pressed', 'true');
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
