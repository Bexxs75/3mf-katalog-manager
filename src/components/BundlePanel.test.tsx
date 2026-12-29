import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { BundlePanel, type BundleViewActions } from './BundlePanel';
import { UiDensityProvider } from '../hooks/UiDensityContext';
import { LanguageProvider } from '../i18n/LanguageContext';
import { de } from '../i18n/de';
import { buildCards } from '../lib/bundles';
import { panelMembers } from '../lib/bundlePanel';
import { makeModelFile } from '../test/factories';
import type { Bundle, BundleKind, ModelFile } from '../types';

vi.mock('../lib/api/files', () => ({ listFileImages: vi.fn().mockResolvedValue([]) }));

beforeEach(() => { localStorage.clear(); localStorage.setItem('3mf-katalog-language', 'de'); });
afterEach(cleanup);

const plateTime = (seconds: number, complete = true) => ({ plateCount: 1, printSeconds: seconds, ...(complete ? { printSecondsComplete: true as const } : {}) });
function fixture(kind: BundleKind, longName?: string) {
  const models: ModelFile[] = [
    makeModelFile({ id: 'a', name: 'Wall 04.3mf', fileType: '3mf', tags: ['home', 'holder'], license: 'CC-BY-4.0', estimatedWeightG: 38, printStatus: 'printed',
      materials: [{ name: 'PLA', displayColor: null }], printFacts: plateTime(6720), fileSizeBytes: 2_400_000 }),
    makeModelFile({ id: 'b', name: longName ?? 'Wall 06.3mf', fileType: '3mf', tags: ['home'], license: 'CC-BY-NC-4.0', estimatedWeightG: 36, printStatus: 'not_printed',
      materials: [{ name: 'PETG', displayColor: null }], printFacts: plateTime(4440), fileSizeBytes: 2_300_000 }),
    makeModelFile({ id: 'c', name: 'Wall raw.stl', fileType: 'stl', tags: ['holder', 'home'], license: 'CC-BY-4.0', printStatus: 'not_printed', queuePosition: 2, fileSizeBytes: 5_800_000 }),
  ];
  const bundle: Bundle = { id: 'b1', name: 'Wall holder', kind, createdAt: '2026-11-01T00:00:00Z', members: [
    { fileId: 'a', position: 0, label: '0.4 mm nozzle', inTrash: false }, { fileId: 'b', position: 1, label: null, inTrash: false }, { fileId: 'c', position: 2, label: 'Raw', inTrash: false }] };
  const card = buildCards(models, [bundle], { collapse: true })[0];
  if (card.type !== 'bundle') throw new Error('expected a bundle card');
  return { models, bundle, card };
}

function setup(kind: BundleKind, extra: { actions?: Partial<BundleViewActions>; onSetLicense?: boolean; longName?: string; overlay?: boolean } = {}) {
  const { models, bundle, card } = fixture(kind, extra.longName);
  const handlers = {
    onOpenMember: vi.fn(), onSetPrinted: vi.fn(), onSetFavorite: vi.fn(), onAddTag: vi.fn(), onQueue: vi.fn(),
    onSetLicense: vi.fn().mockResolvedValue(undefined), onSetCreator: vi.fn().mockResolvedValue(undefined),
  };
  const base = { onEdit: vi.fn(), onDissolve: vi.fn(), onRemoveMember: vi.fn() };
  // The ask state lives in the caller; a tiny host keeps it like the app does.
  function Host() {
    const [ask, setAsk] = useState<string | null>(null);
    const actions: BundleViewActions = { ...base, queueAskBundleId: ask, setQueueAskBundleId: setAsk, ...extra.actions };
    return <LanguageProvider><UiDensityProvider><div className={`detail-panel-shell ${extra.overlay ? 'detail-panel-overlay' : ''}`}><BundlePanel card={card} members={panelMembers(bundle, models)} allTags={['home', 'holder', 'other']}
      displayPreference="thumbnail" actions={actions} onOpenMember={handlers.onOpenMember} onSetPrinted={handlers.onSetPrinted}
      onSetFavorite={handlers.onSetFavorite} onAddTag={handlers.onAddTag} onSetLicense={extra.onSetLicense === false ? undefined : handlers.onSetLicense} onSetCreator={handlers.onSetCreator}
      onQueue={handlers.onQueue} /></div></UiDensityProvider></LanguageProvider>;
  }
  render(<Host />);
  return { ...handlers, ...base, models };
}

describe('BundlePanel layout', () => {
  it.each(['compact', 'comfort'])('uses the model panel width and scrolling structure in %s density', density => {
    localStorage.setItem('3mf-katalog-density', density);
    setup('variants', { overlay: true });
    const aside = screen.getByRole('complementary');
    expect(aside.parentElement).toHaveClass('detail-panel-shell', 'detail-panel-overlay');
    expect(aside).toHaveClass('flex-none', 'flex', 'flex-col', 'min-h-0', 'bg-[var(--panel)]', 'border-l', 'border-[var(--line)]');
    if (density === 'compact') expect(aside).toHaveClass('w-[336px]');
    else expect(aside).toHaveStyle({ width: '380px' });
    expect(aside.firstElementChild).toHaveAttribute('data-bundle-panel');
    expect(aside.firstElementChild).toHaveClass('flex-1', 'min-w-0', 'overflow-y-auto', 'overflow-x-hidden', 'break-words');
  });

  it.each(['compact', 'comfort'])('constrains long member filenames in the list and variant picker in %s density', density => {
    localStorage.setItem('3mf-katalog-density', density);
    const longName = `${'VeryLongUnbrokenFilename'.repeat(30)}.3mf`;
    setup('variants', { longName });
    const list = screen.getByRole('list', { name: de.bundleMembers });
    const name = within(list).getByText(longName);
    // The whole name stays readable: it wraps instead of being cut off.
    expect(name).toHaveClass('min-w-0', 'break-words');
    expect(name.closest('li')).toHaveClass('min-w-0');
    fireEvent.click(screen.getByRole('button', { name: de.bundleQueueOpen }));
    const picker = screen.getByRole('group', { name: de.bundleQueueWhich });
    expect(within(picker).getByText(longName)).toHaveClass('min-w-0', 'break-words');
  });
});

describe('BundlePanel content', () => {
  it('names the bundle, its kind and title model, and lists every member with label, status and a Title badge', () => {
    setup('variants');
    expect(screen.getByRole('heading', { level: 2, name: 'Wall holder' })).toBeInTheDocument();
    expect(screen.getByText('Bündel · Varianten')).toBeInTheDocument();
    expect(screen.getByText(/Titelmodell: 0.4 mm nozzle/)).toBeInTheDocument();
    const list = screen.getByRole('list', { name: de.bundleMembers });
    const items = within(list).getAllByRole('listitem');
    expect(items).toHaveLength(3);
    expect(within(items[0]).getByText('0.4 mm nozzle')).toBeInTheDocument();
    expect(within(items[0]).getByText(de.bundleDlgTitleBadge)).toBeInTheDocument();
    expect(within(items[0]).getByText(de.printStatusPrinted)).toBeInTheDocument();
    expect(within(items[1]).getByText('Wall 06.3mf')).toBeInTheDocument();
    expect(within(items[2]).getByRole('button', { name: new RegExp(de.printStatusNotPrinted) })).toBeInTheDocument();
  });

  it('opens a member and the title model by their buttons', () => {
    const { onOpenMember } = setup('variants');
    fireEvent.click(screen.getByRole('button', { name: /Wall 06.3mf/ }));
    expect(onOpenMember).toHaveBeenLastCalledWith('b');
    fireEvent.click(screen.getByRole('button', { name: de.bundleOpenTitle }));
    expect(onOpenMember).toHaveBeenLastCalledWith('a');
  });

  it('shows the union of tags, "mixed" licenses and the printed count', () => {
    setup('variants');
    const summary = screen.getByRole('region', { name: de.bundleSummary });
    expect(within(summary).getAllByRole('listitem').map(item => item.textContent)).toEqual(['#holder', '#home']);
    expect(within(summary).getByText(de.bundleLicenseMixed)).toBeInTheDocument();
    expect(within(summary).getByText('1 von 3 gedruckt')).toBeInTheDocument();
  });

  it('adds up print time and weight for parts, saying "at least" when a part lacks the value', () => {
    setup('parts');
    const summary = screen.getByRole('region', { name: de.bundleSummary });
    // The STL has neither a time nor a weight, so both sums are incomplete.
    expect(within(summary).getByText(de.bundleAtLeast.replace('{value}', '3 h 6 min'))).toBeInTheDocument();
    expect(within(summary).getByText(/mindestens 74/)).toBeInTheDocument();
  });

  it('does not add up variants: time and weight stay with the members', () => {
    setup('variants');
    const summary = screen.getByRole('region', { name: de.bundleSummary });
    expect(within(summary).getAllByText(de.bundlePerVariant)).toHaveLength(2);
    expect(within(summary).queryByText(/mindestens/)).toBeNull();
  });
});

describe('BundlePanel actions', () => {
  it('marks the members that are not printed yet, announces it, and turns the button around', () => {
    const { onSetPrinted } = setup('parts');
    fireEvent.click(screen.getByRole('button', { name: 'Alle 3 als gedruckt markieren' }));
    expect(onSetPrinted).toHaveBeenCalledOnce();
    expect(onSetPrinted.mock.calls[0][0].map((model: ModelFile) => model.id)).toEqual(['b', 'c']);
    expect(onSetPrinted.mock.calls[0][1]).toBe(true);
    expect(screen.getByRole('status')).toHaveTextContent('Alle 3 als gedruckt markiert.');
  });

  it('marks all as favorites', () => {
    const { onSetFavorite } = setup('parts');
    fireEvent.click(screen.getByRole('button', { name: 'Alle 3 als Favoriten markieren' }));
    expect(onSetFavorite.mock.calls[0][0].map((model: ModelFile) => model.id)).toEqual(['a', 'b', 'c']);
    expect(onSetFavorite.mock.calls[0][1]).toBe(true);
  });

  it('adds a tag only to the members that lack it, and gives focus back to its button', () => {
    const { onAddTag } = setup('parts');
    const opener = screen.getByRole('button', { name: de.bundleApplyTag });
    fireEvent.click(opener);
    expect(opener).toHaveAttribute('aria-expanded', 'true');
    const input = screen.getByPlaceholderText(de.addTagPlaceholder);
    fireEvent.change(input, { target: { value: 'holder' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onAddTag).toHaveBeenCalledOnce();
    expect(onAddTag.mock.calls[0][0].map((model: ModelFile) => model.id)).toEqual(['b']);
    expect(onAddTag.mock.calls[0][1]).toBe('holder');
    expect(screen.getByRole('status')).toHaveTextContent('Tag „holder“ zu allen 3 Mitgliedern hinzugefügt.');
    expect(opener).toHaveFocus();
  });

  it('sets the license for every member', async () => {
    const { onSetLicense } = setup('parts');
    fireEvent.click(screen.getByRole('button', { name: de.bundleApplyLicense }));
    fireEvent.click(screen.getByRole('button', { name: de.licenseSave }));
    await screen.findByText('Lizenz für alle 3 Mitglieder gesetzt.');
    expect(onSetLicense).toHaveBeenCalledWith(['a', 'b', 'c'], null);
  });

  it('sets the creator for every member and returns focus to its button', async () => {
    const { onSetCreator } = setup('parts');
    const opener = screen.getByRole('button', { name: de.bundleApplyCreator });
    fireEvent.click(opener);
    fireEvent.change(screen.getByRole('textbox', { name: de.metaCreator }), { target: { value: ' Anna ' } });
    fireEvent.click(screen.getByRole('button', { name: de.creatorSave }));
    await screen.findByText('Ersteller für alle 3 Mitglieder gesetzt.');
    expect(onSetCreator).toHaveBeenCalledWith(['a', 'b', 'c'], 'Anna');
    expect(opener).toHaveFocus();
  });

  it('closes an open editor with Escape and returns focus to its button', () => {
    setup('parts');
    const opener = screen.getByRole('button', { name: de.bundleApplyTag });
    fireEvent.click(opener);
    const input = screen.getByPlaceholderText(de.addTagPlaceholder);
    // The first Escape closes the suggestion list, the second the editor (the field's own rule).
    fireEvent.keyDown(input, { key: 'Escape' });
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(screen.queryByPlaceholderText(de.addTagPlaceholder)).toBeNull();
    expect(opener).toHaveFocus();
  });

  it('passes edit and dissolve on to the app, with the pressed button as the focus target', () => {
    const { onEdit, onDissolve } = setup('parts');
    const edit = screen.getByRole('button', { name: de.bundleEdit });
    fireEvent.click(edit);
    expect(onEdit).toHaveBeenCalledWith('b1', edit);
    fireEvent.click(screen.getByRole('button', { name: de.bundleDissolve }));
    expect(onDissolve).toHaveBeenCalledWith('b1');
  });
});

describe('BundlePanel queue', () => {
  it('asks "Which variant?" for variants and queues only the chosen one', () => {
    const { onQueue } = setup('variants');
    const opener = screen.getByRole('button', { name: de.bundleQueueOpen });
    fireEvent.click(opener);
    const group = screen.getByRole('group', { name: de.bundleQueueWhich });
    const radios = within(group).getAllByRole('radio');
    expect(radios).toHaveLength(3);
    expect(radios[0]).toHaveFocus();
    expect(radios[0]).toBeChecked();
    // A variant that is queued already says so and cannot be queued twice.
    fireEvent.click(radios[2]);
    expect(within(group).getByText(de.bundleQueueIn)).toBeInTheDocument();
    expect(within(group).getByRole('button', { name: de.bundleQueueAddVariant })).toBeDisabled();
    fireEvent.click(radios[1]);
    fireEvent.click(within(group).getByRole('button', { name: de.bundleQueueAddVariant }));
    expect(onQueue).toHaveBeenCalledOnce();
    expect(onQueue.mock.calls[0][0].map((model: ModelFile) => model.id)).toEqual(['b']);
    expect(screen.getByRole('status')).toHaveTextContent('1 Modell zur Warteschlange hinzugefügt.');
    expect(screen.queryByRole('group', { name: de.bundleQueueWhich })).toBeNull();
    expect(opener).toHaveFocus();
  });

  it('cancels the question with the button and with Escape', () => {
    const { onQueue } = setup('variants');
    const opener = screen.getByRole('button', { name: de.bundleQueueOpen });
    fireEvent.click(opener);
    fireEvent.click(screen.getByRole('button', { name: de.cancel }));
    expect(screen.queryByRole('group', { name: de.bundleQueueWhich })).toBeNull();
    expect(opener).toHaveFocus();
    fireEvent.click(opener);
    fireEvent.keyDown(screen.getByRole('group', { name: de.bundleQueueWhich }), { key: 'Escape' });
    expect(screen.queryByRole('group', { name: de.bundleQueueWhich })).toBeNull();
    expect(onQueue).not.toHaveBeenCalled();
  });

  it('queues all parts that are not in the queue yet', () => {
    const { onQueue } = setup('parts');
    fireEvent.click(screen.getByRole('button', { name: de.bundleQueueOpen }));
    expect(screen.getByText('Bei Teilen kommen alle 3 Teile in die Warteschlange.')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Alle 3 zur Warteschlange hinzufügen' }));
    expect(onQueue.mock.calls[0][0].map((model: ModelFile) => model.id)).toEqual(['a', 'b']);
    expect(screen.getByRole('status')).toHaveTextContent('2 Modelle zur Warteschlange hinzugefügt.');
  });

  it('opens the question when the app asks for it (card menu)', () => {
    setup('variants', { actions: { queueAskBundleId: 'b1' } });
    expect(screen.getByRole('group', { name: de.bundleQueueWhich })).toBeInTheDocument();
  });
});

describe('BundlePanel member menu', () => {
  it('toggles parts without navigating, opens the selection and clears it on a plain click', () => {
    const onOpenInSlicer = vi.fn();
    const { onOpenMember } = setup('parts', { actions: { onOpenInSlicer } });
    const [a, b, c] = within(screen.getByRole('list', { name: de.bundleMembers })).getAllByRole('button');
    fireEvent.click(a, { ctrlKey: true });
    expect(a).toHaveFocus();
    expect(a).toHaveClass('focus:outline', 'focus:outline-2', 'focus:outline-[var(--accent)]');
    fireEvent.click(b, { ctrlKey: true });
    expect(b).toHaveFocus();
    expect(onOpenMember).not.toHaveBeenCalled();
    expect(a).toHaveAttribute('aria-pressed', 'true');
    expect(b).toHaveAttribute('aria-pressed', 'true');
    fireEvent.click(screen.getByRole('button', { name: 'Auswahl im Slicer öffnen (2)' }));
    expect(onOpenInSlicer).toHaveBeenCalledExactlyOnceWith(['a', 'b']);
    fireEvent.contextMenu(b, { ctrlKey: true });
    fireEvent.click(b, { ctrlKey: true });
    expect(b).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('menuitem')).toHaveFocus();
    fireEvent.click(screen.getByRole('menuitem'));
    expect(onOpenInSlicer).toHaveBeenLastCalledWith(['a', 'b']);
    fireEvent.contextMenu(c);
    fireEvent.click(screen.getByRole('menuitem', { name: de.viewerOpenSlicer }));
    expect(onOpenInSlicer).toHaveBeenLastCalledWith(['c']);
    fireEvent.click(a, { metaKey: true });
    expect(a).toHaveAttribute('aria-pressed', 'false');
    const slot = screen.getByText('Auswahl im Slicer öffnen (1)').parentElement;
    expect(slot).toHaveClass('min-h-10');
    fireEvent.click(b);
    expect(onOpenMember).toHaveBeenCalledExactlyOnceWith('b');
    expect(b).toHaveAttribute('aria-pressed', 'false');
    expect(screen.queryByText(/Auswahl im Slicer öffnen/)).toBeNull();
    expect(slot).toBeInTheDocument();
  });

  it('offers "Open in slicer" for the right-clicked member and opens only that one', () => {
    const onOpenInSlicer = vi.fn();
    setup('variants', { actions: { onOpenInSlicer } });
    const list = screen.getByRole('list', { name: de.bundleMembers });
    fireEvent.contextMenu(within(list).getAllByRole('button')[1]);
    const menu = screen.getByRole('menu', { name: de.bundleMemberMenu });
    fireEvent.click(within(menu).getByRole('menuitem', { name: de.viewerOpenSlicer }));
    expect(onOpenInSlicer).toHaveBeenCalledTimes(1);
    expect(onOpenInSlicer).toHaveBeenCalledWith(['b']);
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('opens the menu with the menu key and closes it with Escape', () => {
    setup('variants', { actions: { onOpenInSlicer: vi.fn() } });
    const list = screen.getByRole('list', { name: de.bundleMembers });
    fireEvent.keyDown(within(list).getAllByRole('button')[0], { key: 'ContextMenu' });
    expect(screen.getByRole('menu', { name: de.bundleMemberMenu })).toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('shows no menu where the app cannot open a slicer', () => {
    setup('variants');
    const list = screen.getByRole('list', { name: de.bundleMembers });
    fireEvent.contextMenu(within(list).getAllByRole('button')[0]);
    expect(screen.queryByRole('menu')).toBeNull();
  });
});
