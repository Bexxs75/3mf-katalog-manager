import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { LeaveGuard } from '../lib/splitterGuard';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { de } from '../i18n/de';
import type { ModelFile } from '../types';
import { SplitterView } from './SplitterView';
import { SplitModelButton } from './SplitModelButton';
import { SplitterNavigationContext } from '../hooks/SplitterNavigationContext';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));
// The content itself is covered by the dialog tests; here only what the area hands over matters.
const control = { save: vi.fn(), cancelRun: vi.fn() };
vi.mock('./SplitterWorkspace', () => ({
  SplitterWorkspace: ({ fileId, modelName, shell, areaMode, controlRef, onGuardChange }: { fileId: string; modelName: string; areaMode?: boolean; controlRef?: { current: unknown }; onGuardChange?: (s: { running: boolean; unsaved: boolean }) => void; shell: (p: { body: React.ReactNode; footer: React.ReactNode; busy: boolean }) => React.ReactNode }) => {
    if (controlRef) controlRef.current = control;
    return <div data-testid="workspace" data-file={fileId} data-area={String(!!areaMode)}>
      <button onClick={() => onGuardChange?.({ running: false, unsaved: true })}>make unsaved</button>
      <button onClick={() => onGuardChange?.({ running: true, unsaved: false })}>make running</button>
      {shell({ body: <p>{modelName}</p>, footer: <span>footer</span>, busy: false })}
    </div>;
  },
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

describe('SplitterView leave question', () => {
  const open = async (props: Partial<Parameters<typeof SplitterView>[0]> = {}) => {
    renderView({ initialModel: { id: '1', name: 'Turm.3mf' }, ...props });
    await screen.findByTestId('workspace');
  };
  beforeEach(() => { control.save.mockReset().mockResolvedValue(true); control.cancelRun.mockReset(); });

  it('switches the model at once when nothing would be lost', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'Anker.stl' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2');
  });

  it('asks before switching away from an unsaved result and stays on cancel', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    fireEvent.click(screen.getByRole('button', { name: 'Anker.stl' }));
    const dialog = await screen.findByRole('dialog', { name: de.splitLeaveTitleUnsaved });
    fireEvent.click(within(dialog).getByRole('button', { name: de.splitCancel }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '1');
    expect(control.save).not.toHaveBeenCalled();
  });

  it('discards the result and switches', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    fireEvent.click(screen.getByRole('button', { name: 'Anker.stl' }));
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveDiscard }));
    await waitFor(() => expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2'));
    expect(control.save).not.toHaveBeenCalled();
  });

  it('saves first and switches only after the save worked', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    fireEvent.click(screen.getByRole('button', { name: 'Anker.stl' }));
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveSave }));
    await waitFor(() => expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2'));
    expect(control.save).toHaveBeenCalledOnce();
  });

  it('stays when the save failed', async () => {
    control.save.mockResolvedValue(false);
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    fireEvent.click(screen.getByRole('button', { name: 'Anker.stl' }));
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveSave }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '1');
  });

  it('stops a running calculation when the user leaves anyway, with no save offered', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make running' }));
    fireEvent.click(screen.getByRole('button', { name: 'Anker.stl' }));
    const dialog = await screen.findByRole('dialog', { name: de.splitLeaveTitleRunning });
    expect(within(dialog).queryByRole('button', { name: de.splitLeaveSave })).toBeNull();
    fireEvent.click(within(dialog).getByRole('button', { name: de.splitLeaveStopRun }));
    await waitFor(() => expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2'));
    expect(control.cancelRun).toHaveBeenCalledOnce();
  });

  it('answers the same question for leaving the area', async () => {
    const guard: { current: LeaveGuard | null } = { current: null };
    await open({ leaveGuardRef: guard });
    const proceed = vi.fn();
    expect(guard.current!(proceed)).toBe(false);
    expect(proceed).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    act(() => { expect(guard.current!(proceed)).toBe(true); });
    expect(proceed).toHaveBeenCalledOnce();
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveDiscard }));
    await waitFor(() => expect(proceed).toHaveBeenCalledTimes(2));
  });

  it('closes the question with Escape', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    fireEvent.click(screen.getByRole('button', { name: 'Anker.stl' }));
    await screen.findByRole('dialog');
    fireEvent.keyDown(document, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '1');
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
