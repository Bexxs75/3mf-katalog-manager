import { expectLiteralInput } from '../test/expectLiteralInput';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { deferSplitterClose, type LeaveGuard } from '../lib/splitterGuard';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { de } from '../i18n/de';
import type { ModelFile } from '../types';
import { SplitterView } from './SplitterView';
import { SplitModelButton } from './SplitModelButton';
import { SplitterNavigationContext } from '../hooks/SplitterNavigationContext';
import { AiAccessContext } from '../hooks/AiAccessContext';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));
// The content itself is covered by the workspace tests; here only what the area hands over matters.
const control = { save: vi.fn(), cancelRun: vi.fn() };
vi.mock('./SplitterWorkspace', () => ({
  SplitterWorkspace: ({ fileId, modelName, controlRef, onGuardChange, onChangeModel, onLeaveRequest }: { fileId: string; modelName: string; controlRef?: { current: unknown }; onGuardChange?: (s: { running: boolean; unsaved: boolean }) => void; onChangeModel?: () => void; onLeaveRequest?: (proceed: () => void) => boolean }) => {
    if (controlRef) controlRef.current = control;
    return <div data-testid="workspace" data-file={fileId}>
      <p>{modelName}</p>
      <button onClick={() => onGuardChange?.({ running: false, unsaved: true })}>make unsaved</button>
      <button onClick={() => onGuardChange?.({ running: true, unsaved: false })}>make running</button>
      <button onClick={() => onLeaveRequest?.(() => { document.title = 'went back'; })}>request back</button>
      <button onClick={onChangeModel}>{de.splitModelChange}</button>
    </div>;
  },
}));
vi.mock('../hooks/useModelImages', () => ({ useModelImages: () => new Map() }));

const model = (id: string, name: string, fileType = '3mf') => ({ id, name, fileType } as ModelFile);
const models = [model('1', 'Turm.3mf'), model('2', 'Anker.stl', 'stl'), model('3', 'Plan.gcode', 'gcode')];

function renderView(props: Partial<Parameters<typeof SplitterView>[0]> = {}) {
  render(<LanguageProvider><SplitterView models={models} {...props} /></LanguageProvider>);
}
const picker = () => screen.getByRole('dialog', { name: de.splitterAreaPick });
/** Opens the picker from the empty area or with "Change model" and picks a model by clicking it. */
function pickModel(name: string) {
  const empty = screen.queryByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) });
  fireEvent.click(empty ?? screen.getByRole('button', { name: de.splitModelChange }));
  fireEvent.click(within(picker()).getByRole('option', { name: new RegExp(name.replace('.', '\\.')) }));
}

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
});

describe('SplitterView', () => {
  it('(c) without a model shows one large picker area, the tools greyed out, and no model list', async () => {
    renderView();
    const area = await screen.findByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) });
    expect(area).toHaveTextContent(de.splitterPickFromCatalog);
    expect(screen.getByText(de.splitterAreaEmptyText)).toBeInTheDocument();
    expect(screen.queryByTestId('workspace')).toBeNull();
    expect(screen.queryByRole('option')).toBeNull();
    for (const tile of within(screen.getByRole('list', { name: de.splitToolsLabel })).getAllByRole('button')) {
      expect(tile).toHaveAttribute('aria-disabled', 'true');
      expect(tile).toHaveAccessibleDescription(de.splitToolNeedsModel);
    }
  });

  it('the picker lists only 3MF/STL models, searches and works with the keyboard', async () => {
    renderView();
    fireEvent.click(await screen.findByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) }));
    const dialog = picker();
    expect(within(dialog).getAllByRole('option').map(o => o.textContent)).toEqual(['Anker.stlstl', 'Turm.3mf3mf']);
    const search = within(dialog).getByRole('combobox', { name: de.splitterAreaSearch });
    expectLiteralInput(search);
    expect(search).toHaveFocus();
    fireEvent.keyDown(search, { key: 'ArrowDown' });
    expect(within(dialog).getAllByRole('option')[1]).toHaveAttribute('aria-selected', 'true');
    fireEvent.change(search, { target: { value: 'ank' } });
    expect(within(dialog).getAllByRole('option')).toHaveLength(1);
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '2');
  });

  // #198: "-" sorts before "." in the collation, so with the ending the saved parts came first.
  it('lists a model before the parts saved from it, so Enter after a search picks the model', async () => {
    renderView({ models: [model('p1', 'deskbuddy-cyd-case-geteilt_Teil01.3mf'), model('p2', 'deskbuddy-cyd-case-geteilt_Teil02.3mf'), model('o', 'deskbuddy-cyd-case.3mf')] });
    fireEvent.click(await screen.findByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) }));
    const search = within(picker()).getByRole('combobox', { name: de.splitterAreaSearch });
    fireEvent.change(search, { target: { value: 'deskbuddy' } });
    expect(within(picker()).getAllByRole('option').map(o => o.textContent)).toEqual(['deskbuddy-cyd-case.3mf3mf', 'deskbuddy-cyd-case-geteilt_Teil01.3mf3mf', 'deskbuddy-cyd-case-geteilt_Teil02.3mf3mf']);
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', 'o');
  });

  it('names the type of models loaded in full by their ending and counts in the singular', async () => {
    // A model whose detail was opened is loaded in full and has no `fileType` any more.
    const full = [{ id: '4', name: 'Kugel.3mf' } as ModelFile, { id: '5', name: 'Platte.step' } as ModelFile];
    renderView({ models: full });
    fireEvent.click(await screen.findByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) }));
    expect(within(picker()).getAllByRole('option').map(o => o.textContent)).toEqual(['Kugel.3mf3mf']);
    expect(within(picker()).getByText('1 Modell')).toBeInTheDocument();
  });

  it('says so when the search finds nothing and closes with Escape', async () => {
    renderView();
    fireEvent.click(await screen.findByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) }));
    // The list sits in a frame of fixed height, so the dialog does not jump while the search narrows it.
    const frame = within(picker()).getByTestId('split-picker-frame');
    expect(frame.className).toMatch(/(^|\s)h-\[/);
    fireEvent.change(within(picker()).getByRole('combobox'), { target: { value: 'zzz' } });
    expect(within(picker()).getByText(de.splitterAreaNoModels)).toBeInTheDocument();
    expect(within(picker()).getByTestId('split-picker-frame')).toBe(frame);
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });

  it('(a) opens the splitter content for the chosen model without any add-on check', async () => {
    renderView();
    await screen.findByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) });
    pickModel('Anker.stl');
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '2');
  });

  it('preselects the model handed over by "Open in splitter"', async () => {
    renderView({ initialModel: { id: '1', name: 'Turm.3mf' } });
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '1');
    fireEvent.click(screen.getByRole('button', { name: de.splitModelChange }));
    expect(within(picker()).getByRole('option', { name: /Turm/ })).toHaveAttribute('aria-selected', 'true');
  });
});

describe('SplitterView leave question', () => {
  const open = async (props: Partial<Parameters<typeof SplitterView>[0]> = {}) => {
    renderView({ initialModel: { id: '1', name: 'Turm.3mf' }, ...props });
    await screen.findByTestId('workspace');
  };
  beforeEach(() => { control.save.mockReset().mockResolvedValue(true); control.cancelRun.mockReset(); });

  it('defers window close only for unsaved results and honours Stay and Discard', async () => {
    await open();
    const close = vi.fn();
    expect(deferSplitterClose(close)).toBe(false);
    fireEvent.click(screen.getByText('make running'));
    expect(deferSplitterClose(close)).toBe(false);
    fireEvent.click(screen.getByText('make unsaved'));
    act(() => { expect(deferSplitterClose(close)).toBe(true); });
    fireEvent.click(screen.getByRole('button', { name: de.splitLeaveStay }));
    expect(close).not.toHaveBeenCalled();
    act(() => { expect(deferSplitterClose(close)).toBe(true); });
    fireEvent.click(screen.getByRole('button', { name: de.splitLeaveDiscard }));
    expect(close).toHaveBeenCalledOnce();
    expect(control.save).not.toHaveBeenCalled();
  });

  it.each([true, false])('waits for a successful save before closing the window (saved: %s)', async saved => {
    await open();
    const close = vi.fn();
    let finish!: (ok: boolean) => void;
    control.save.mockReturnValue(new Promise<boolean>(resolve => { finish = resolve; }));
    fireEvent.click(screen.getByText('make unsaved'));
    act(() => { deferSplitterClose(close); });
    fireEvent.click(screen.getByRole('button', { name: de.splitLeaveSave }));
    act(() => { expect(deferSplitterClose(close)).toBe(true); });
    expect(close).not.toHaveBeenCalled();
    await act(async () => { finish(saved); });
    expect(close).toHaveBeenCalledTimes(saved ? 1 : 0);
    expect(control.save).toHaveBeenCalledOnce();
  });

  it('switches the model at once when nothing would be lost', async () => {
    await open();
    pickModel('Anker.stl');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2');
  });

  it('asks before switching away from an unsaved result and stays on cancel', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    pickModel('Anker.stl');
    const dialog = await screen.findByRole('dialog', { name: de.splitLeaveTitleUnsaved });
    fireEvent.click(within(dialog).getByRole('button', { name: de.splitLeaveStay }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '1');
    expect(control.save).not.toHaveBeenCalled();
  });

  it('hands the same question to the workspace for the way back to the settings', async () => {
    document.title = '';
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'request back' }));
    expect(document.title).toBe('went back');
    document.title = '';
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    fireEvent.click(screen.getByRole('button', { name: 'request back' }));
    expect(document.title).toBe('');
    fireEvent.click(within(await screen.findByRole('dialog', { name: de.splitLeaveTitleUnsaved })).getByRole('button', { name: de.splitLeaveStay }));
    expect(document.title).toBe('');
    fireEvent.click(screen.getByRole('button', { name: 'request back' }));
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveDiscard }));
    await waitFor(() => expect(document.title).toBe('went back'));
    document.title = '';
    fireEvent.click(screen.getByRole('button', { name: 'request back' }));
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveSave }));
    await waitFor(() => expect(document.title).toBe('went back'));
    expect(control.save).toHaveBeenCalledOnce();
  });

  it('discards the result and switches', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    pickModel('Anker.stl');
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveDiscard }));
    await waitFor(() => expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2'));
    expect(control.save).not.toHaveBeenCalled();
  });

  it('saves first and switches only after the save worked', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    pickModel('Anker.stl');
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveSave }));
    await waitFor(() => expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2'));
    expect(control.save).toHaveBeenCalledOnce();
  });

  it('stays when the save failed', async () => {
    control.save.mockResolvedValue(false);
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    pickModel('Anker.stl');
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveSave }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '1');
  });

  it('stops a running calculation when the user leaves anyway, with no save offered', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make running' }));
    pickModel('Anker.stl');
    const dialog = await screen.findByRole('dialog', { name: de.splitLeaveTitleRunning });
    expect(within(dialog).queryByRole('button', { name: de.splitLeaveSave })).toBeNull();
    // "Bleiben" next to "Abbrechen und gehen", not a second "Abbrechen" that means the opposite.
    expect(within(dialog).getByRole('button', { name: de.splitLeaveStay })).toBeInTheDocument();
    expect(within(dialog).queryByRole('button', { name: de.splitCancel })).toBeNull();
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
    pickModel('Anker.stl');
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

  describe('connect hint after "Mit KI im Splitter bearbeiten"', () => {
    const base = { enabled: true, connections: 0, bridgeDir: '/b', mcpProgram: '/p', modelOffered: true, remembered: true, previewMode: 'off' as const, startError: null };
    const withAi = (connections: number, props: Partial<Parameters<typeof SplitterView>[0]>) => render(<LanguageProvider>
      <AiAccessContext.Provider value={{ status: { ...base, connections }, active: true }}>
        <SplitterView models={models} initialModel={{ id: '1', name: 'Turm.3mf' }} {...props} /></AiAccessContext.Provider></LanguageProvider>);

    it('opening_with_ai_marker_shows_connect_hint_when_no_client', async () => {
      withAi(0, { aiMarker: true });
      expect(await screen.findByRole('status')).toHaveTextContent(de.splitterAiConnectHint);
    });

    it('shows no hint once a client is connected, without the marker, or while the access is off', async () => {
      const first = withAi(1, { aiMarker: true });
      await screen.findByTestId('workspace');
      expect(screen.queryByText(de.splitterAiConnectHint)).toBeNull();
      first.unmount();
      const second = withAi(0, {});
      await screen.findByTestId('workspace');
      expect(screen.queryByText(de.splitterAiConnectHint)).toBeNull();
      second.unmount();
      render(<LanguageProvider><AiAccessContext.Provider value={{ status: { ...base, enabled: false }, active: false }}>
        <SplitterView models={models} initialModel={{ id: '1', name: 'Turm.3mf' }} aiMarker /></AiAccessContext.Provider></LanguageProvider>);
      await screen.findByTestId('workspace');
      expect(screen.queryByText(de.splitterAiConnectHint)).toBeNull();
    });
  });
});
