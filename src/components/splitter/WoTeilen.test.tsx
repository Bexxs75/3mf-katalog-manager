import { act, configure, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../../test/renderWithDiagnostics';
import { describeSplitModel, type DescribeModelResult, type DescribeObject } from '../../lib/api/splitter';
import { WoTeilen, fitNotes } from './WoTeilen';
import { de } from '../../i18n/de';
import { en } from '../../i18n/en';
import { es } from '../../i18n/es';
import { fr } from '../../i18n/fr';
import { formatCount } from '../../i18n/types';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));
vi.mock('../../lib/api/splitter', async importOriginal => ({ ...(await importOriginal<typeof import('../../lib/api/splitter')>()), describeSplitModel: vi.fn() }));

// The whole suite runs in parallel workers; a loaded machine needs more than the default second.
configure({ asyncUtilTimeout: 5000 });

const object = (objectId: number, max: [number, number, number], fit: DescribeObject['fit']): DescribeObject => ({
  objectId, name: `Figur ${objectId}`, triangles: 1200, bboxMin: [0, 0, 0], bboxMax: max, sizeMm: max, bodies: 1, watertight: true,
  filaments: [{ filament: 1, triangles: 1200, areaMm2: 10, color: '#ff0000', name: 'PLA rot' }], fit,
});
const plane = (axis: 0 | 1 | 2, at: number) => ({ origin: [0, 0, 0].map((_, k) => (k === axis ? at : 5)) as [number, number, number], normal: [0, 0, 0].map((_, k) => (k === axis ? 1 : 0)) as [number, number, number] });

const fitsAnswer: DescribeModelResult = {
  objectCount: 1, complete: true, objectsSkipped: 0, triangles: 1200, sizeMm: [100.5, 50, 20], bodies: 1, watertight: true, filaments: [],
  fit: { fitsAsIs: true, usableMm: [252, 252, 256], notFitting: [] }, suggestions: [], objects: [object(1, [100.5, 50, 20], { fits: true, overshootMm: 0, bestUp: 'z' })],
};
const tooBig: DescribeModelResult = {
  objectCount: 1, complete: true, objectsSkipped: 0, triangles: 1200, sizeMm: [600, 50, 300], bodies: 1, watertight: false, filaments: [],
  fit: { fitsAsIs: false, usableMm: [252, 252, 256], notFitting: [1] },
  suggestions: [
    { objectId: 1, axis: 'x', extentMm: 600, limitMm: 252, planes: [plane(0, 200), plane(0, 400)], complete: true },
    { objectId: 1, axis: 'z', extentMm: 300, limitMm: 256, planes: [plane(2, 150.55)], complete: true },
  ],
  objects: [{ ...object(1, [600, 50, 300], { fits: false, overshootMm: 44.2, bestUp: 'z' }), watertight: false }],
};

const describe_ = vi.mocked(describeSplitModel);
const printer = { id: 'p1', name: 'Kobra S1' };

function show(extra: Partial<React.ComponentProps<typeof WoTeilen>> = {}) {
  const onApply = vi.fn();
  const onPreview = vi.fn();
  const view = render(<LanguageProvider><WoTeilen fileId="7" printer={printer} scope={undefined} onApply={onApply} onPreview={onPreview} {...extra} /></LanguageProvider>);
  const again = (next: Partial<React.ComponentProps<typeof WoTeilen>> = {}) => view.rerender(<LanguageProvider><WoTeilen fileId="7" printer={printer} scope={undefined} onApply={onApply} onPreview={onPreview} {...extra} {...next} /></LanguageProvider>);
  return { onApply, onPreview, again };
}
const header = () => screen.getByRole('button', { name: new RegExp(de.splitWhereTitle) });
/** The panel is open and the reset that follows every answer has run: a click before that would be undone by it. */
const opened = async () => {
  await waitFor(() => expect(header()).toHaveAttribute('aria-expanded', 'true'));
  await act(async () => {});
};

beforeEach(() => { localStorage.setItem('3mf-katalog-language', 'de'); describe_.mockReset(); });
afterEach(() => localStorage.clear());

describe('WoTeilen', () => {
  it('measures while loading and does not block: the header says so and the panel stays closed without a choice', async () => {
    let finish: (r: DescribeModelResult) => void = () => {};
    describe_.mockReturnValue(new Promise(resolve => { finish = resolve; }));
    show();
    expect(describe_).toHaveBeenCalledWith('7', 'p1');
    expect(header()).toHaveTextContent(de.splitWhereLoading);
    expect(header()).toHaveAttribute('aria-expanded', 'false');
    await act(async () => finish(fitsAnswer));
    expect(header()).toHaveTextContent(de.splitWhereFits);
  });

  it('fits: one line, closed; opening shows the facts with decimal comma and no suggestions', async () => {
    describe_.mockResolvedValue(fitsAnswer);
    show();
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereFits));
    expect(header()).toHaveAttribute('aria-expanded', 'false');
    fireEvent.click(header());
    expect(header()).toHaveAttribute('aria-expanded', 'true');
    const panel = document.getElementById(header().getAttribute('aria-controls')!)!;
    expect(panel).not.toHaveAttribute('hidden');
    expect(panel).toHaveTextContent('100,5 × 50 × 20 mm');
    expect(panel).toHaveTextContent(de.splitWhereFitsText.replace('{0}', 'Kobra S1'));
    expect(within(panel).queryByRole('checkbox')).toBeNull();
    expect(within(panel).getByText('PLA rot')).toBeInTheDocument();
  });

  it('fits upright as a single object: the plain message, no hints', async () => {
    describe_.mockResolvedValue(fitsAnswer);
    show();
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereFits));
    const panel = document.getElementById(header().getAttribute('aria-controls')!)!;
    expect(panel).toHaveTextContent(de.splitWhereFitsText.replace('{0}', 'Kobra S1'));
    expect(panel).not.toHaveTextContent(de.splitWhereFitsEach);
    expect(panel.textContent).not.toContain(de.splitWhereFitsTurned.replace('{0}', 'Y'));
    expect(fitNotes(fitsAnswer.objects, undefined)).toEqual({ turnedUp: undefined, several: false });
  });

  it('omits the turned note when the object also fits upright', async () => {
    describe_.mockResolvedValue({ ...fitsAnswer, objects: [object(1, [100, 50, 200], { fits: true, overshootMm: 0, bestUp: 'y', fitsUpright: true })] });
    show();
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereFits));
    const panel = document.getElementById(header().getAttribute('aria-controls')!)!;
    expect(panel).not.toHaveTextContent(de.splitWhereFitsTurned.replace('{0}', 'Y'));
  });

  it.each([
    { fitsUpright: false },
    {},
  ])('shows the turned note for fit details %j', async (uprightFit) => {
    describe_.mockResolvedValue({ ...fitsAnswer, objects: [object(1, [100, 50, 300], { fits: true, overshootMm: 0, bestUp: 'y', ...uprightFit })] });
    show();
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereFits));
    const panel = document.getElementById(header().getAttribute('aria-controls')!)!;
    expect(panel).toHaveTextContent(de.splitWhereFitsTurned.replace('{0}', 'Y'));
    expect(panel).not.toHaveTextContent(de.splitWhereFitsEach);
  });

  it('fits with several objects: says that each one is checked on its own', async () => {
    const two = [object(1, [100, 50, 20], { fits: true, overshootMm: 0, bestUp: 'z' }), object(2, [80, 50, 20], { fits: true, overshootMm: 0, bestUp: 'z' })];
    describe_.mockResolvedValue({ ...fitsAnswer, objectCount: 2, objects: two });
    show();
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereFits));
    const panel = document.getElementById(header().getAttribute('aria-controls')!)!;
    expect(panel).toHaveTextContent(de.splitWhereFitsEach);
    expect(panel.textContent).not.toContain(de.splitWhereFitsTurned.replace('{0}', 'Y'));
    expect(fitNotes(two, [2])).toEqual({ turnedUp: undefined, several: false });
  });

  it('does not fit: opens by itself, says how much is missing in the best position and offers every axis ticked', async () => {
    describe_.mockResolvedValue(tooBig);
    const { onPreview } = show();
    await opened();
    expect(header()).toHaveTextContent(formatCount(de.splitWhereNoFitCuts, 3, 'de'));
    const panel = document.getElementById(header().getAttribute('aria-controls')!)!;
    expect(panel).toHaveTextContent(de.splitWhereMissingUpright.replace('{0}', '44,2').replace('{1}', '252 × 252 × 256'));
    expect(panel).toHaveTextContent(de.splitWhereNotWatertight);
    expect(within(panel).getAllByRole('checkbox')).toHaveLength(2);
    expect(within(panel).getByRole('checkbox', { name: /X \(Breite\): 2 Ebenen bei 200 \/ 400 mm/ })).toBeChecked();
    expect(within(panel).getByRole('checkbox', { name: /Z \(Höhe\): 1 Ebene bei 150,6 mm/ })).toBeChecked();
    expect(panel).toHaveTextContent(de.splitWhereParts.replace('{0}', '6'));
    expect(within(panel).getByRole('button', { name: de.splitWhereApply.replace('{0}', '3') })).toBeEnabled();
    // The ticked planes are drawn in the preview only while the card is being looked at.
    expect(onPreview).toHaveBeenLastCalledWith(null);
    const card = screen.getByRole('region', { name: de.splitWhereTitle });
    fireEvent.pointerEnter(card);
    expect(onPreview).toHaveBeenLastCalledWith([
      { id: 'where-x-200', axis: 'x', position: 200, tilt: 0, tiltDirection: 0 },
      { id: 'where-x-400', axis: 'x', position: 400, tilt: 0, tiltDirection: 0 },
      { id: 'where-z-150.6', axis: 'z', position: 150.6, tilt: 0, tiltDirection: 0 },
    ]);
    fireEvent.pointerLeave(card);
    expect(onPreview).toHaveBeenLastCalledWith(null);
    // Keyboard: focus inside shows it, leaving the card hides it.
    fireEvent.focus(header());
    expect(onPreview).toHaveBeenLastCalledWith(expect.arrayContaining([expect.objectContaining({ id: 'where-x-200' })]));
    fireEvent.blur(header(), { relatedTarget: document.body });
    expect(onPreview).toHaveBeenLastCalledWith(null);
  });

  it('names a turned best position', async () => {
    describe_.mockResolvedValue({ ...tooBig, objects: [object(1, [600, 50, 300], { fits: false, overshootMm: 309, bestUp: 'y' })] });
    show();
    await opened();
    expect(screen.getByRole('region', { name: de.splitWhereTitle })).toHaveTextContent(de.splitWhereMissingTurned.replace('{0}', '309').replace('{1}', '252 × 252 × 256').replace('{2}', 'Y'));
  });

  it('unticking an axis changes the count and what is taken over; nothing ticked disables taking over', async () => {
    describe_.mockResolvedValue(tooBig);
    const { onApply, onPreview } = show();
    await opened();
    fireEvent.pointerEnter(screen.getByRole('region', { name: de.splitWhereTitle }));
    fireEvent.click(screen.getByRole('checkbox', { name: /Z \(Höhe\)/ }));
    const apply = screen.getByRole('button', { name: de.splitWhereApply.replace('{0}', '2') });
    expect(onPreview).toHaveBeenLastCalledWith([expect.objectContaining({ id: 'where-x-200' }), expect.objectContaining({ id: 'where-x-400' })]);
    fireEvent.click(apply);
    expect(onApply).toHaveBeenCalledWith([expect.objectContaining({ axis: 'x', position: 200 }), expect.objectContaining({ axis: 'x', position: 400 })]);
    expect(screen.getByText(formatCount(de.splitWhereApplied, 2, 'de'))).toBeInTheDocument();
    // After taking over, the preview of the suggestion is gone, and ticking again offers it anew.
    expect(onPreview).toHaveBeenLastCalledWith(null);
    fireEvent.click(screen.getByRole('checkbox', { name: /X \(Breite\)/ }));
    expect(screen.getByText(de.splitWhereNothing)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.splitWhereApply.replace('{0}', '0') })).toBeDisabled();
  });

  it('drops "taken over" once the plane tool no longer holds those planes (undo)', async () => {
    describe_.mockResolvedValue(tooBig);
    const { again } = show();
    await opened();
    fireEvent.click(screen.getByRole('button', { name: de.splitWhereApply.replace('{0}', '3') }));
    again({ currentPlaneIds: ['where-x-200', 'where-x-400', 'where-z-150.6'] });
    expect(screen.getByText(formatCount(de.splitWhereApplied, 3, 'de'))).toBeInTheDocument();
    // The arrow top left took the planes back: the tool holds its own plane again.
    again({ currentPlaneIds: ['plane-1'] });
    expect(screen.queryByText(formatCount(de.splitWhereApplied, 3, 'de'))).toBeNull();
    expect(screen.getByRole('button', { name: de.splitWhereApply.replace('{0}', '3') })).toBeEnabled();
  });

  it('remembers a closed panel for all models and lets the user\'s choice win over the automatic one', async () => {
    describe_.mockResolvedValue(tooBig);
    const first = show();
    await opened();
    fireEvent.click(header());
    expect(header()).toHaveAttribute('aria-expanded', 'false');
    expect(localStorage.getItem('3mf-katalog-split-where-open')).toBe('closed');
    expect(first.onPreview).toHaveBeenLastCalledWith(null);
    first.again({ fileId: '8' });
    await waitFor(() => expect(describe_).toHaveBeenCalledWith('8', 'p1'));
    // A freshly opened splitter reads the same choice.
    render(<LanguageProvider><WoTeilen fileId="9" printer={printer} scope={undefined} onApply={vi.fn()} /></LanguageProvider>);
    await waitFor(() => expect(screen.getAllByRole('button', { name: new RegExp(de.splitWhereTitle) })[1]).toHaveTextContent(de.splitWhereNoFitCuts.other.replace('{count}', '3')));
    expect(screen.getAllByRole('button', { name: new RegExp(de.splitWhereTitle) })[1]).toHaveAttribute('aria-expanded', 'false');
  });

  it('the header is a button with aria-expanded that controls the panel and toggles by keyboard activation', async () => {
    describe_.mockResolvedValue(fitsAnswer);
    show();
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereFits));
    const button = header();
    expect(button.tagName).toBe('BUTTON');
    expect(document.getElementById(button.getAttribute('aria-controls')!)).toHaveAttribute('hidden');
    button.focus();
    fireEvent.click(button);
    expect(document.activeElement).toBe(button);
    expect(document.getElementById(button.getAttribute('aria-controls')!)).not.toHaveAttribute('hidden');
  });

  it('narrows to the chosen figures without asking the engine again', async () => {
    describe_.mockResolvedValue({
      ...tooBig, objects: [object(1, [600, 50, 300], { fits: false, overshootMm: 44.2, bestUp: 'z' }), { ...object(2, [10, 10, 10], { fits: true, overshootMm: 0, bestUp: 'z' }) }],
    });
    const { again } = show();
    await opened();
    expect(describe_).toHaveBeenCalledTimes(1);
    expect(screen.getByText(de.splitWherePlanes.replace('{0}', '3'))).toBeInTheDocument();
    again({ scope: [2] });
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereFits));
    expect(describe_).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('checkbox')).toBeNull();
  });

  it('asks again for another printer and drops the answer of the earlier one', async () => {
    let late: (r: DescribeModelResult) => void = () => {};
    describe_.mockReturnValueOnce(new Promise(resolve => { late = resolve; })).mockResolvedValueOnce(fitsAnswer);
    const { again } = show();
    again({ printer: { id: 'p2', name: 'Voron' } });
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereFits));
    expect(describe_).toHaveBeenLastCalledWith('7', 'p2');
    await act(async () => late(tooBig));
    expect(header()).toHaveTextContent(de.splitWhereFits);
  });

  it('measures without a fit check when there is no printer', async () => {
    describe_.mockResolvedValue({ ...fitsAnswer, fit: undefined });
    show({ printer: null });
    expect(describe_).toHaveBeenCalledWith('7', null);
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereNoPrinter));
    fireEvent.click(header());
    expect(screen.getByText(de.splitWhereNoPrinterText)).toBeInTheDocument();
  });

  it('an error blocks nothing: it is shown, can be retried, and the retry works', async () => {
    describe_.mockRejectedValueOnce({ message: 'splitterFailed', expected: true, params: ['splitterErrGeometryFailed'] }).mockResolvedValueOnce(fitsAnswer);
    show();
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereFailed));
    // The panel opens by itself so that the retry is at hand.
    expect(header()).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByText(de.splitWhereFailedTitle)).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent(de.splitterErrGeometryFailed);
    expect(screen.getByText(de.splitWhereFailedHint)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: de.splitWhereRetry }));
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereFits));
    expect(describe_).toHaveBeenCalledTimes(2);
  });

  it('says it is not available where there is no engine (null answer, as in the web)', async () => {
    describe_.mockResolvedValue(null);
    const { onApply } = show();
    await waitFor(() => expect(header()).toHaveTextContent(de.splitWhereUnavailable));
    fireEvent.click(header());
    expect(screen.getByRole('note')).toHaveTextContent(de.splitWhereUnavailableText);
    expect(onApply).not.toHaveBeenCalled();
  });

  it('cannot take planes over while something runs, nor more than the tool carries', async () => {
    describe_.mockResolvedValue(tooBig);
    show({ disabled: true });
    await opened();
    expect(screen.getByRole('button', { name: de.splitWhereApply.replace('{0}', '3') })).toBeDisabled();
  });

  it('refuses to take over more planes than the plane tool carries', async () => {
    const planes = Array.from({ length: 17 }, (_, i) => plane(0, 10 + i * 5));
    describe_.mockResolvedValue({ ...tooBig, suggestions: [{ objectId: 1, axis: 'x', extentMm: 600, limitMm: 30, planes, complete: false }] });
    const { onPreview } = show();
    await opened();
    expect(screen.getByText(de.splitWhereTooMany.replace('{0}', '16'))).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Ebenen übernehmen/ })).toBeDisabled();
    expect(onPreview).toHaveBeenLastCalledWith(null);
    expect(screen.getByText(de.splitWhereAxisIncomplete)).toBeInTheDocument();
  });
});

describe('WoTeilen texts', () => {
  it.each([['de', de], ['en', en], ['es', es], ['fr', fr]] as const)('%s has every text', (_, dictionary) => {
    for (const [key, value] of Object.entries(dictionary)) {
      if (!key.startsWith('splitWhere')) continue;
      expect(typeof value === 'string' ? value : value.one && value.other).toBeTruthy();
    }
    expect(Object.keys(dictionary).filter(k => k.startsWith('splitWhere')).length).toBe(Object.keys(de).filter(k => k.startsWith('splitWhere')).length);
  });
});
