import { fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { de } from '../../i18n/de';
import { en } from '../../i18n/en';
import { es } from '../../i18n/es';
import { fr } from '../../i18n/fr';
import { AiProposalsPanel } from './AiProposalsPanel';
import { show } from './testSupport';
import type { AiProposal } from '../../lib/api/splitter';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('../../lib/events', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));

const proposal = (over: Partial<AiProposal> = {}): AiProposal => ({
  id: 'p1', state: 'pending', kind: 'cut', fileId: '7', step: { op: 'cut', planes: [{ z: 5 }] },
  title: 'Cut it in two', rationale: 'Fits the bed then', failure: null, connected: true, sessionId: null, ...over,
});
const backend = (list: AiProposal[], enabled = true) => vi.mocked(invoke).mockImplementation(async (command: string) => {
  if (command === 'splitter_ai_status') return { enabled, connections: 1, bridgeDir: '/x', modelOffered: true };
  if (command === 'splitter_ai_proposals') return list;
  return undefined;
});
const open = () => { const p = { fileId: '7', disabled: false, onBusy: vi.fn(), onResult: vi.fn() }; show(<AiProposalsPanel {...p} />); return p; };

beforeEach(() => { vi.mocked(invoke).mockReset(); });

describe('AiProposalsPanel', () => {
  it('offers approve and reject for a waiting proposal and shows the plan step', async () => {
    backend([proposal()]);
    open();
    expect(await screen.findByRole('heading', { name: de.aiProposalPending })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.aiProposalApprove })).toBeEnabled();
    expect(screen.getByRole('button', { name: de.aiProposalReject })).toBeEnabled();
    expect(screen.getByText(/"planes"/).tagName).toBe('PRE');
    expect(screen.getByText(de.aiProposalAiText)).toBeInTheDocument();
  });

  it('renders the AI text as plain text, never as markup', async () => {
    backend([proposal({ title: '<img src=x onerror=alert(1)>', rationale: '**bold** <b>x</b>' })]);
    open();
    const container = document.body;
    expect(await screen.findByText('<img src=x onerror=alert(1)>')).toBeInTheDocument();
    expect(screen.getByText('**bold** <b>x</b>')).toBeInTheDocument();
    expect(container.querySelector('img')).toBeNull();
    expect(container.querySelector('b')).toBeNull();
  });

  it('approving asks the backend to run the proposal and releases the busy state afterwards', async () => {
    backend([proposal()]);
    const p = open();
    fireEvent.click(await screen.findByRole('button', { name: de.aiProposalApprove }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('splitter_ai_approve', expect.objectContaining({ proposalId: 'p1' })));
    expect(p.onBusy).toHaveBeenLastCalledWith(false);
  });

  it('shows a finished proposal with its result button and a failed one with a way to hide it', async () => {
    backend([proposal({ id: 'a', state: 'done', sessionId: 's' }), proposal({ id: 'b', state: 'failed', failure: 'x' })]);
    open();
    expect(await screen.findByRole('button', { name: de.aiProposalShowResult })).toBeInTheDocument();
    expect(screen.getByText(de.aiProposalFailed)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: de.aiProposalDismiss }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('splitter_ai_dismiss', { proposalId: 'b' }));
  });

  it('stays hidden while the access is off and nothing is listed, and ignores other models', async () => {
    backend([proposal({ fileId: '8' })], false);
    open();
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('splitter_ai_proposals'));
    expect(screen.queryByRole('region')).toBeNull();
    expect(screen.queryByText(de.aiProposalPending)).toBeNull();
  });

  it('has its texts in every language', () => {
    for (const dict of [de, en, es, fr]) {
      for (const key of ['settingsSecAi', 'aiAccessConsent', 'aiAccessConnections', 'aiProposalPending', 'aiProposalApprove', 'aiProposalAiText', 'aiProposalKindColorSplit'] as const) expect(dict[key], key).toBeTruthy();
      expect(dict.aiAccessConnections).toContain('{0}');
    }
  });
});
