import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { de } from '../../i18n/de';
import { en } from '../../i18n/en';
import { es } from '../../i18n/es';
import { fr } from '../../i18n/fr';
import { AiProposalsPanel, proposedPlanes } from './AiProposalsPanel';
import { show } from './testSupport';
import type { AiProposal, AiProposalReview } from '../../lib/api/splitter';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('../../lib/events', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));

const review = (over: Partial<AiProposalReview> = {}): AiProposalReview => ({
  modelName: 'Dragon.3mf', steps: [{ op: 'cut', planes: [{ kind: 'axis', axis: 'z', offsetMm: 5 }], cap: true }], objects: [],
  runParts: null, printer: null, printerMissing: false, digest: 'd1', ...over,
});
const proposal = (over: Partial<AiProposal> = {}): AiProposal => ({
  id: 'p1', state: 'pending', kind: 'cut', fileId: '7', review: review(),
  title: 'Cut it in two', rationale: 'Fits the bed then', failure: null, after: null, connected: true, sessionId: null, ...over,
});
const printer = { name: 'Bambu X1C', bedShape: 'rect' as const, bedWidthMm: 256, bedDepthMm: 256, bedDiameterMm: null, heightMm: 250, marginMm: 2, keepOuts: 1 };
const backend = (list: AiProposal[], enabled = true, extra: Record<string, () => unknown> = {}) => vi.mocked(invoke).mockImplementation(async (command: string) => {
  if (command === 'splitter_ai_status') return { enabled, connections: 1, bridgeDir: '/x', mcpProgram: null, modelOffered: true };
  if (command === 'splitter_ai_proposals') return list;
  if (extra[command]) return extra[command]();
  return undefined;
});
const open = () => { const p = { fileId: '7', disabled: false, onBusy: vi.fn(), onRun: vi.fn(), onResult: vi.fn() }; show(<AiProposalsPanel {...p} />); return p; };
const commands = () => vi.mocked(invoke).mock.calls.map(c => c[0]);

beforeEach(() => { vi.mocked(invoke).mockReset(); });

describe('AiProposalsPanel', () => {
  it('offers approve and reject for a waiting proposal and shows the plan step', async () => {
    backend([proposal()]);
    open();
    expect(await screen.findByRole('heading', { name: de.aiProposalPending })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.aiProposalApprove })).toBeEnabled();
    expect(screen.getByRole('button', { name: de.aiProposalReject })).toBeEnabled();
    expect(screen.getByText('planes › 1 › offsetMm')).toBeInTheDocument();
    expect(screen.getByText(de.aiProposalAiText)).toBeInTheDocument();
  });

  it('shows the app-resolved model, printer with bed limits, objects and every step apart from the AI text', async () => {
    backend([proposal({
      kind: 'fit', title: 'Use printer Prusa MK4 with a 360 mm bed',
      review: review({ printer, objects: [3], steps: [{ op: 'fit', maxParts: 4 }, { op: 'repair', objectId: 3 }] }),
    })]);
    open();
    const box = await screen.findByTestId('ai-proposal-review');
    expect(box).toHaveTextContent(de.aiProposalAppChecked);
    expect(box).toHaveTextContent('Dragon.3mf');
    expect(box).toHaveTextContent('Bambu X1C');
    expect(box).toHaveTextContent(de.aiProposalBedRect.replace('{w}', '256').replace('{d}', '256'));
    expect(box).toHaveTextContent(de.aiProposalPrinterLimits.replace('{h}', '250').replace('{m}', '2').replace('{k}', '1'));
    expect(box).toHaveTextContent('maxParts');
    expect(box).toHaveTextContent('objectId');
    // The AI's words stay outside the box the app vouches for.
    expect(box).not.toHaveTextContent('Prusa MK4');
    expect(screen.getByText('Use printer Prusa MK4 with a 360 mm bed')).toBeInTheDocument();
  });

  it('cannot approve a proposal whose printer no longer resolves', async () => {
    backend([proposal({ kind: 'fit', review: review({ printerMissing: true }) })]);
    open();
    expect(await screen.findByText(de.aiProposalPrinterMissing)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.aiProposalApprove })).toBeDisabled();
  });

  it('approves exactly the review shown and shows the newer state when the app refuses a changed one', async () => {
    let list = [proposal({ review: review({ printer, digest: 'old' }) })];
    vi.mocked(invoke).mockImplementation(async (command: string) => {
      if (command === 'splitter_ai_status') return { enabled: true, connections: 1, bridgeDir: '/x', modelOffered: true };
      if (command === 'splitter_ai_proposals') return list;
      if (command === 'splitter_ai_approve') {
        // The printer was edited after the list was shown: the app refuses, the proposal stays waiting.
        list = [proposal({ review: review({ printer: { ...printer, name: 'Bambu X1C (edited)', heightMm: 180 }, digest: 'new' }) })];
        throw Object.assign(new Error('splitterAiReviewChanged'), { expected: true });
      }
      return undefined;
    });
    open();
    fireEvent.click(await screen.findByRole('button', { name: de.aiProposalApprove }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('splitter_ai_approve', expect.objectContaining({ proposalId: 'p1', reviewDigest: 'old' })));
    expect(await screen.findByText('Bambu X1C (edited)')).toBeInTheDocument();
    expect(screen.getByText(de.errSplitterAiReviewChanged)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.aiProposalApprove })).toBeEnabled();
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
    await waitFor(() => expect(p.onBusy).toHaveBeenLastCalledWith(false));
  });

  it('tells the window which proposal runs, so its cancel reaches that run', async () => {
    backend([proposal()]);
    const p = open();
    fireEvent.click(await screen.findByRole('button', { name: de.aiProposalApprove }));
    await waitFor(() => expect(p.onRun).toHaveBeenLastCalledWith(null));
    expect(p.onRun).toHaveBeenCalledWith('p1');
  });

  it('fetches a finished result from the app after the window was opened again, then dismisses it', async () => {
    // A fresh panel: nothing of the approval is known here, only the app's list.
    backend([proposal({ state: 'done', sessionId: 's1' })], true, {
      splitter_ai_open_result: () => ({ sessionId: 's1', result: {}, files: ['part-01.stl'], fileInfo: [] }),
    });
    const p = open();
    fireEvent.click(await screen.findByRole('button', { name: de.aiProposalShowResult }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('splitter_ai_dismiss', { proposalId: 'p1' }));
    expect(invoke).toHaveBeenCalledWith('splitter_ai_open_result', { proposalId: 'p1' });
    expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ sessionId: 's1', files: ['part-01.stl'] }));
    const order = commands();
    expect(order.indexOf('splitter_ai_open_result')).toBeLessThan(order.indexOf('splitter_ai_dismiss'));
  });

  it('keeps the entry when the result cannot be fetched or is empty', async () => {
    backend([proposal({ state: 'done', sessionId: 's1' })], true, {
      splitter_ai_open_result: () => Promise.reject(Object.assign(new Error('splitterAiProposalGone'), { expected: true })),
    });
    const p = open();
    fireEvent.click(await screen.findByRole('button', { name: de.aiProposalShowResult }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('splitter_ai_open_result', { proposalId: 'p1' }));
    await waitFor(() => expect(screen.getByRole('button', { name: de.aiProposalShowResult })).toBeEnabled());
    expect(commands()).not.toContain('splitter_ai_dismiss');
    expect(p.onResult).not.toHaveBeenCalled();

    vi.mocked(invoke).mockReset();
    backend([proposal({ state: 'done', sessionId: 's1' })], true, {
      splitter_ai_open_result: () => ({ sessionId: 's1', result: {}, files: [], fileInfo: [] }),
    });
    fireEvent.click(screen.getByRole('button', { name: de.aiProposalShowResult }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('splitter_ai_open_result', { proposalId: 'p1' }));
    await waitFor(() => expect(screen.getByRole('button', { name: de.aiProposalShowResult })).toBeEnabled());
    expect(commands()).not.toContain('splitter_ai_dismiss');
    expect(p.onResult).not.toHaveBeenCalled();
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

  it('reports the planes of an open cut proposal for the preview and takes them back when it is settled', async () => {
    let list = [proposal({ review: review({ steps: [{ op: 'cut', planes: [
      { kind: 'axis', axis: 'y', offsetMm: 90 }, { kind: 'free', origin: [1, 2, 3], normal: [0, 1, 1] }] }] }) })];
    vi.mocked(invoke).mockImplementation(async (command: string) => {
      if (command === 'splitter_ai_status') return { enabled: true, connections: 1, bridgeDir: '/x', mcpProgram: null, modelOffered: true };
      if (command === 'splitter_ai_proposals') return list;
      if (command === 'splitter_ai_reject') { list = [proposal({ state: 'rejected' })]; }
      return undefined;
    });
    const onPlanes = vi.fn();
    show(<AiProposalsPanel fileId="7" disabled={false} onBusy={vi.fn()} onResult={vi.fn()} onPlanes={onPlanes} />);
    await waitFor(() => expect(onPlanes).toHaveBeenLastCalledWith([
      { origin: [0, 90, 0], normal: [0, 1, 0] }, { origin: [1, 2, 3], normal: [0, 1, 1] }]));
    fireEvent.click(await screen.findByRole('button', { name: de.aiProposalReject }));
    await waitFor(() => expect(onPlanes).toHaveBeenLastCalledWith([]));
  });

  it('draws only the planes of pending cut proposals', () => {
    const fit = proposal({ kind: 'fit', review: review({ steps: [{ op: 'fit' }] }) });
    expect(proposedPlanes([proposal({ state: 'approved' }), fit])).toEqual([]);
    expect(proposedPlanes([proposal()])).toEqual([{ origin: [0, 0, 5], normal: [0, 0, 1] }]);
    expect(proposedPlanes([proposal({ review: review({ steps: [{ op: 'cut', planes: [{ kind: 'axis', axis: 'w', offsetMm: 1 }, { kind: 'free', origin: [1, 2], normal: [0, 0, 1] }] }] }) })])).toEqual([]);
  });

  describe('chains', () => {
    const chain = (first: Partial<AiProposal> = {}, second: Partial<AiProposal> = {}): AiProposal[] => [
      proposal({ id: 'p1', title: 'First step', ...first }),
      proposal({ id: 'p2', kind: 'connectors', state: 'waiting', after: 'p1', title: 'Second step', review: review({ steps: [{ op: 'connectors' }] }), ...second }),
    ];

    it('waiting_step_has_no_approve_button_and_names_its_predecessor', async () => {
      backend(chain());
      open();
      const articles = await screen.findAllByRole('article');
      expect(articles).toHaveLength(2);
      const second = articles[1];
      expect(second).toHaveTextContent(de.aiProposalWaitingFor.replace('{n}', '1'));
      expect(second.querySelector('button')).toBeNull();
      expect(second).not.toHaveTextContent(de.aiProposalRunGone);
      expect(articles[0].querySelectorAll('button')).toHaveLength(2);
      expect(screen.getAllByRole('button', { name: de.aiProposalApprove })).toHaveLength(1);
    });

    it('approving_step_one_makes_step_two_approvable', async () => {
      let list = chain();
      vi.mocked(invoke).mockImplementation(async (command: string) => {
        if (command === 'splitter_ai_status') return { enabled: true, connections: 1, bridgeDir: '/x', mcpProgram: null, modelOffered: true };
        if (command === 'splitter_ai_proposals') return list;
        if (command === 'splitter_ai_approve') { list = chain({ state: 'done' }, { state: 'pending' }); return { sessionId: 's', result: {}, files: [] }; }
        return undefined;
      });
      open();
      fireEvent.click(await screen.findByRole('button', { name: de.aiProposalApprove }));
      await waitFor(() => expect(screen.getAllByRole('article')[1].querySelector('button')).not.toBeNull());
      const second = screen.getAllByRole('article')[1];
      expect(second).not.toHaveTextContent(de.aiProposalWaitingFor.replace('{n}', '1'));
      expect(within(second).getByRole('button', { name: de.aiProposalApprove })).toBeEnabled();
    });

    it('rejecting_step_one_strikes_out_successors', async () => {
      let list = chain();
      vi.mocked(invoke).mockImplementation(async (command: string) => {
        if (command === 'splitter_ai_status') return { enabled: true, connections: 1, bridgeDir: '/x', mcpProgram: null, modelOffered: true };
        if (command === 'splitter_ai_proposals') return list;
        if (command === 'splitter_ai_reject') { list = chain({ state: 'rejected' }, { state: 'rejected', failure: 'splitterAiPredecessorRejected' }); return undefined; }
        return undefined;
      });
      open();
      fireEvent.click(await screen.findByRole('button', { name: de.aiProposalReject }));
      await waitFor(() => expect(screen.getAllByRole('article')[1]).toHaveAttribute('data-struck', 'true'));
      expect(screen.getAllByRole('article')[0]).not.toHaveAttribute('data-struck');
      expect(invoke).toHaveBeenCalledWith('splitter_ai_reject', { proposalId: 'p1' });
    });

    it('a successor dropped with its predecessor does not say that the user rejected it', async () => {
      backend([
        proposal({ id: 'p1', state: 'rejected' }),
        proposal({ id: 'p2', state: 'rejected', failure: 'predecessor_rejected', after: 'p1' }),
        proposal({ id: 'p3', state: 'rejected', failure: 'predecessor_failed', after: 'p2' }),
      ]);
      open();
      const [own, rejected, failed] = await screen.findAllByRole('article');
      expect(own).toHaveTextContent(de.aiProposalRejected);
      for (const article of [rejected, failed]) {
        expect(article).toHaveTextContent(de.aiProposalPredecessorGone);
        expect(article).not.toHaveTextContent(de.aiProposalRejected);
      }
    });

    it('a connectors step refused for lack of paired cut faces says so in plain words', async () => {
      backend([
        proposal({ id: 'p1', state: 'done' }),
        proposal({ id: 'p2', state: 'rejected', failure: 'no_run', after: 'p1' }),
      ]);
      open();
      const [, refused] = await screen.findAllByRole('article');
      expect(refused).toHaveTextContent(de.aiProposalNoCutFaces);
      expect(refused).not.toHaveTextContent(de.aiProposalFailed);
      expect(refused).not.toHaveTextContent(de.aiProposalRejected);
    });

    it('no_approve_all_control_exists', async () => {
      backend([...chain(), proposal({ id: 'p3', title: 'Third' })]);
      open();
      await screen.findAllByRole('article');
      expect(screen.queryByRole('button', { name: /alle|all|todos|tous/i })).toBeNull();
      // One approve button per step that is pending, never a collective one.
      expect(screen.getAllByRole('button', { name: de.aiProposalApprove })).toHaveLength(2);
    });
  });

  it('paint_review_lists_mode_and_stroke_count', async () => {
    backend([proposal({ kind: 'paint', review: review({ steps: [{ op: 'paint', strokes: [
      { mode: 'height_range', color: 1, zMinMm: 0, zMaxMm: 5 },
      { mode: 'height_range', color: 2, zMinMm: 5, zMaxMm: 9 },
      { mode: 'bucket', color: 3, seed: [0, 0, 1], normal: [0, 0, 1] },
    ], filaments: [] }] }) }), proposal({ id: 'p2', kind: 'simplify', review: review({ steps: [{ op: 'simplify', keepPercent: 50 }] }) })]);
    open();
    const boxes = await screen.findAllByTestId('ai-proposal-review');
    expect(boxes[0]).toHaveTextContent(de.aiProposalPaintSummary.replace('{n}', '3').replace('{modes}', `${de.aiPaintModeHeightRange}, ${de.aiPaintModeBucket}`));
    expect(screen.getByText(de.aiProposalKindPaint)).toBeInTheDocument();
    expect(screen.getByText(de.aiProposalKindSimplify)).toBeInTheDocument();
    expect(boxes[1]).toHaveTextContent('keepPercent');
  });

  it('paint_review_lists_overridden_filament_colours', async () => {
    backend([proposal({ kind: 'paint', review: review({ steps: [{ op: 'paint', strokes: [{ mode: 'height_range', color: 1, zMinMm: 0, zMaxMm: 5 }],
      filaments: [{ filament: 2, color: '#ff0000' }, { filament: 5, color: '#00ff00' }] }] }) }), proposal({ id: 'p2', kind: 'paint', review: review({ steps: [{ op: 'paint', strokes: [{ mode: 'height_range', color: 1, zMinMm: 0, zMaxMm: 5 }], filaments: [] }] }) })]);
    open();
    const lines = await screen.findAllByTestId('ai-paint-filaments');
    // Only the proposal that sets colours has the line, and it is outside the scroll box of raw values.
    expect(lines).toHaveLength(1);
    expect(lines[0]).toHaveTextContent(de.aiProposalPaintFilaments.replace('{list}', '2: #ff0000, 5: #00ff00'));
  });

  it('review_box_shows_no_ai_chosen_step_id', async () => {
    // Names the AI gave its chain steps are not values the app determined.
    backend([proposal({ review: review({ steps: [{ op: 'cut', id: 'geprueft_harmlos', after: 'vorher', cap: true }] }) })]);
    open();
    const box = await screen.findByTestId('ai-proposal-review');
    expect(box).toHaveTextContent('cap');
    expect(box).not.toHaveTextContent('geprueft_harmlos');
    expect(box).not.toHaveTextContent('vorher');
  });

  it('has its texts in every language', () => {
    for (const dict of [de, en, es, fr]) {
      for (const key of ['settingsSecAi', 'aiAccessConsent', 'aiAccessConnections', 'aiProposalPending', 'aiProposalApprove', 'aiProposalAiText', 'aiProposalKindColorSplit',
        'aiProposalAppChecked', 'aiProposalModel', 'aiProposalPrinter', 'aiProposalPrinterNone', 'aiProposalPrinterMissing', 'aiProposalObjects',
        'aiProposalObjectsAll', 'aiProposalRunGone', 'errSplitterAiReviewChanged', 'aiProposalKindPaint', 'aiProposalKindSimplify', 'aiProposalWaitingFor',
        'aiProposalStepNumber', 'aiProposalPaintSummary', 'aiProposalPaintFilaments', 'aiPaintModeHeightRange', 'aiPaintModeBucket', 'aiPaintModeSmart'] as const) expect(dict[key], key).toBeTruthy();
      expect(dict.aiAccessConnections).toContain('{0}');
      expect(dict.aiProposalBedRect).toMatch(/\{w\}.*\{d\}/);
      expect(dict.aiProposalBedCircle).toContain('{d}');
      for (const p of ['{h}', '{m}', '{k}']) expect(dict.aiProposalPrinterLimits).toContain(p);
      expect(dict.aiProposalRunParts).toContain('{n}');
      expect(dict.aiProposalWaitingFor).toContain('{n}');
      expect(dict.aiProposalStepNumber).toContain('{n}');
      expect(dict.aiProposalPaintSummary).toMatch(/\{n\}.*\{modes\}/);
      expect(dict.aiProposalPaintFilaments).toContain('{list}');
    }
  });
});
