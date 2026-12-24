import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { deferSplitterClose, type LeaveGuard } from '../lib/splitterGuard';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { de } from '../i18n/de';
import { makeModelFile } from '../test/factories';
import { UiDensityProvider } from '../hooks/UiDensityContext';
import { SplitterView } from './SplitterView';
import { SplitModelButton } from './SplitModelButton';
import { SplitterNavigationContext } from '../hooks/SplitterNavigationContext';
import { AiAccessContext } from '../hooks/AiAccessContext';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));
// The content itself is covered by the workspace tests; here only what the area hands over matters.
const control = { save: vi.fn(), cancelRun: vi.fn() };
let reportGuard: ((s: { running: boolean; unsaved: boolean }) => void) | undefined;
vi.mock('./SplitterWorkspace', () => ({
  SplitterWorkspace: ({ fileId, modelName, controlRef, onGuardChange, onChangeModel, onLeaveRequest }: { fileId: string; modelName: string; controlRef?: { current: unknown }; onGuardChange?: (s: { running: boolean; unsaved: boolean }) => void; onChangeModel?: () => void; onLeaveRequest?: (proceed: () => void) => boolean }) => {
    if (controlRef) controlRef.current = control;
    reportGuard = onGuardChange;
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
vi.mock('./ModelViewer', () => ({ ModelViewer: ({ fileId }: { fileId: string }) => <div data-testid="viewer" data-file={fileId} /> }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => null) }));

const model = (id: string, name: string, fileType = '3mf') => makeModelFile({ id, name, fileType, folderId: '' });
const models = [model('1', 'Turm.3mf'), model('2', 'Anker.stl', 'stl'), model('3', 'Plan.gcode', 'gcode')];

function renderView(props: Partial<Parameters<typeof SplitterView>[0]> = {}) {
  render(<LanguageProvider><UiDensityProvider><SplitterView models={models} folders={[]} {...props} /></UiDensityProvider></LanguageProvider>);
}
const picker = () => screen.findByRole('dialog', { name: de.splitterAreaPick });
/** Opens the chooser from the empty area or with "Change model" and takes a model with a double click. */
async function pickModel(name: string) {
  const empty = screen.queryByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) });
  fireEvent.click(empty ?? screen.getByRole('button', { name: de.splitModelChange }));
  fireEvent.doubleClick(within(await picker()).getByRole('option', { name }));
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

  it('opens the chooser, which only shows a model on a click and takes it on Enter', async () => {
    renderView();
    fireEvent.click(await screen.findByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) }));
    const dialog = await picker();
    fireEvent.click(within(dialog).getByRole('option', { name: 'Turm.3mf' }));
    expect(screen.queryByTestId('workspace')).toBeNull();
    fireEvent.keyDown(within(dialog).getByRole('combobox', { name: de.splitterAreaSearch }), { key: 'Enter' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '1');
  });

  it('drops the hover colour of the area from the click until the pointer moves over it again', async () => {
    renderView();
    const area = await screen.findByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) });
    expect(area.className).toContain('hover:bg-');
    const focused = vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    const moveTo = (screenX: number) => fireEvent(area, new MouseEvent('pointermove', { bubbles: true, screenX, screenY: 5 }));
    moveTo(10);
    fireEvent.click(area);
    await picker();
    expect(area.className).not.toContain('hover:');
    // What the web view reports when a window opens over the resting pointer.
    moveTo(10);
    expect(area.className).not.toContain('hover:');
    focused.mockReturnValue(false);
    moveTo(11);
    expect(area.className).not.toContain('hover:');
    focused.mockReturnValue(true);
    moveTo(12);
    expect(area.className).toContain('hover:bg-');
    fireEvent.blur(window);
    expect(area.className).not.toContain('hover:');
    focused.mockRestore();
  });

  it('closes the chooser with Escape', async () => {
    renderView();
    fireEvent.click(await screen.findByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) }));
    await picker();
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });

  it('(a) opens the splitter content for the chosen model without any add-on check', async () => {
    renderView();
    await screen.findByRole('button', { name: new RegExp(de.splitterAreaEmptyTitle.replace('?', '\\?')) });
    await pickModel('Anker.stl');
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '2');
  });

  it('preselects the model handed over by "Open in splitter"', async () => {
    renderView({ initialModel: { id: '1', name: 'Turm.3mf' } });
    expect(await screen.findByTestId('workspace')).toHaveAttribute('data-file', '1');
    fireEvent.click(screen.getByRole('button', { name: de.splitModelChange }));
    expect(within(await picker()).getByRole('option', { name: /Turm/ })).toHaveAttribute('aria-selected', 'true');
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
    await pickModel('Anker.stl');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2');
  });

  it('asks before switching away from an unsaved result and stays on cancel', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    await pickModel('Anker.stl');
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
    await pickModel('Anker.stl');
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveDiscard }));
    await waitFor(() => expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2'));
    expect(control.save).not.toHaveBeenCalled();
  });

  it('saves first and switches only after the save worked', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    await pickModel('Anker.stl');
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveSave }));
    await waitFor(() => expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2'));
    expect(control.save).toHaveBeenCalledOnce();
  });

  it('stays when the save failed', async () => {
    control.save.mockResolvedValue(false);
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make unsaved' }));
    await pickModel('Anker.stl');
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: de.splitLeaveSave }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '1');
  });

  it('stops a running calculation when the user leaves anyway, with no save offered', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make running' }));
    await pickModel('Anker.stl');
    const dialog = await screen.findByRole('dialog', { name: de.splitLeaveTitleRunning });
    expect(within(dialog).queryByRole('button', { name: de.splitLeaveSave })).toBeNull();
    // "Bleiben" next to "Abbrechen und gehen", not a second "Abbrechen" that means the opposite.
    expect(within(dialog).getByRole('button', { name: de.splitLeaveStay })).toBeInTheDocument();
    expect(within(dialog).queryByRole('button', { name: de.splitCancel })).toBeNull();
    fireEvent.click(within(dialog).getByRole('button', { name: de.splitLeaveStopRun }));
    await waitFor(() => expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2'));
    expect(control.cancelRun).toHaveBeenCalledOnce();
  });

  it('asks about the result when the calculation finished while the question was open', async () => {
    await open();
    fireEvent.click(screen.getByRole('button', { name: 'make running' }));
    await pickModel('Anker.stl');
    const running = await screen.findByRole('dialog', { name: de.splitLeaveTitleRunning });
    act(() => reportGuard!({ running: false, unsaved: true }));
    fireEvent.click(within(running).getByRole('button', { name: de.splitLeaveStopRun }));
    const unsaved = await screen.findByRole('dialog', { name: de.splitLeaveTitleUnsaved });
    expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '1');
    fireEvent.click(within(unsaved).getByRole('button', { name: de.splitLeaveDiscard }));
    await waitFor(() => expect(screen.getByTestId('workspace')).toHaveAttribute('data-file', '2'));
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
    await pickModel('Anker.stl');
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
        <SplitterView models={models} folders={[]} initialModel={{ id: '1', name: 'Turm.3mf' }} {...props} /></AiAccessContext.Provider></LanguageProvider>);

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
        <SplitterView models={models} folders={[]} initialModel={{ id: '1', name: 'Turm.3mf' }} aiMarker /></AiAccessContext.Provider></LanguageProvider>);
      await screen.findByTestId('workspace');
      expect(screen.queryByText(de.splitterAiConnectHint)).toBeNull();
    });
  });
});
