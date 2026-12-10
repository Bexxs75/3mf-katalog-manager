import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '../lib/transport';
import { LanguageProviderWithDiagnostics } from '../test/renderWithDiagnostics';
import { AiAccessContext } from '../hooks/AiAccessContext';
import { SplitterNavigationContext } from '../hooks/SplitterNavigationContext';
import { SplitAiButton } from './SplitAiButton';
import { de } from '../i18n/de';

vi.mock('../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));

const status = { enabled: true, connections: 0, bridgeDir: '/b', mcpProgram: '/p', modelOffered: false, remembered: true, previewMode: 'off' as const, startError: null };
function show(models: { id: string; name: string; fileType?: string }[], { active = true, noOpen = false, selectedCount }: { active?: boolean; noOpen?: boolean; selectedCount?: number } = {}) {
  const open = vi.fn();
  localStorage.setItem('3mf-katalog-language', 'de');
  render(<LanguageProviderWithDiagnostics>
    <AiAccessContext.Provider value={{ status: active ? status : { ...status, enabled: false }, active }}>
      <SplitterNavigationContext.Provider value={noOpen ? undefined : open}>
        {models.map(m => <SplitAiButton key={m.id} model={m} className="x" selectedCount={selectedCount} />)}
      </SplitterNavigationContext.Provider>
    </AiAccessContext.Provider>
  </LanguageProviderWithDiagnostics>);
  return open;
}
beforeEach(() => { vi.mocked(invoke).mockReset().mockResolvedValue(undefined); });
afterEach(() => { vi.unstubAllEnvs(); });

describe('SplitAiButton', () => {
  it('button_hidden_in_web_and_for_unsplittable_types', () => {
    show([{ id: '1', name: 'Plan.gcode', fileType: 'gcode' }]);
    expect(screen.queryByRole('button')).toBeNull();
    vi.stubEnv('VITE_TARGET', 'web');
    show([{ id: '2', name: 'Turm.3mf', fileType: '3mf' }]);
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('is hidden while the AI access is off', () => {
    show([{ id: '1', name: 'Turm.3mf', fileType: '3mf' }], { active: false });
    expect(screen.queryByRole('button', { name: de.splitterMenuSplitAi })).toBeNull();
  });

  it('is hidden while two or more models are marked, like the menu entry', () => {
    show([{ id: '1', name: 'Turm.3mf', fileType: '3mf' }], { selectedCount: 2 });
    expect(screen.queryByRole('button', { name: de.splitterMenuSplitAi })).toBeNull();
  });

  it('is shown for exactly one marked model', () => {
    show([{ id: '1', name: 'Turm.3mf', fileType: '3mf' }], { selectedCount: 1 });
    expect(screen.getByRole('button', { name: de.splitterMenuSplitAi })).toBeInTheDocument();
  });

  it('is hidden where there is no splitter area', () => {
    show([{ id: '1', name: 'Turm.3mf', fileType: '3mf' }], { noOpen: true });
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('offers the model to the AI and opens the splitter with the AI marker, without switching the access on', async () => {
    const open = show([{ id: '1', name: 'Turm.3mf', fileType: '3mf' }]);
    fireEvent.click(screen.getByRole('button', { name: de.splitterMenuSplitAi }));
    await waitFor(() => expect(open).toHaveBeenCalledWith({ id: '1', name: 'Turm.3mf' }, { ai: true }));
    expect(vi.mocked(invoke).mock.calls).toEqual([['splitter_ai_offer_model', { fileId: '1' }]]);
  });

  it('opens the splitter even when the offer fails', async () => {
    vi.mocked(invoke).mockRejectedValue(new Error('x'));
    const open = show([{ id: '1', name: 'Turm.3mf', fileType: '3mf' }]);
    fireEvent.click(screen.getByRole('button', { name: de.splitterMenuSplitAi }));
    await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
  });

  it('offering_a_second_model_replaces_the_first', async () => {
    const open = show([{ id: '1', name: 'Turm.3mf' }, { id: '2', name: 'Anker.stl', fileType: 'stl' }]);
    const [first, second] = screen.getAllByRole('button', { name: de.splitterMenuSplitAi });
    fireEvent.click(first);
    await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
    fireEvent.click(second);
    await waitFor(() => expect(open).toHaveBeenCalledTimes(2));
    // One model at a time: each offer names its own model, nothing offers both.
    expect(vi.mocked(invoke).mock.calls).toEqual([['splitter_ai_offer_model', { fileId: '1' }], ['splitter_ai_offer_model', { fileId: '2' }]]);
  });
});
