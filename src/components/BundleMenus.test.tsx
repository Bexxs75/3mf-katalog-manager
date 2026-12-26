import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { ContextMenu, type BundleMenuActions } from './ContextMenu';
import { BundleContextMenu } from './BundleContextMenu';
import { BulkActionToolbar, type BulkBundleActions } from './BulkActionToolbar';
import { SelectionAnnouncer } from './SelectionAnnouncer';
import { clickBulkMore, openBulkMore } from '../test/bulkBar';
import { de } from '../i18n/de';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));
beforeEach(() => localStorage.setItem('3mf-katalog-language', 'de'));

const noop = () => {};
function fileMenu(bundleActions?: BundleMenuActions) {
  return render(<LanguageProvider>
    <ContextMenu x={0} y={0} onClose={noop} onOpenInSlicer={noop} onDelete={noop} inQueue={false} onToggleQueue={noop} printed={false}
      onTogglePrintStatus={noop} fileId="1" currentName="a.3mf" onRename={async () => {}} bundleActions={bundleActions} />
  </LanguageProvider>);
}

describe('file context menu, bundle entries', () => {
  it('offers only the actions that apply and closes after one', () => {
    const onClose = vi.fn();
    const onCreate = vi.fn();
    render(<LanguageProvider>
      <ContextMenu x={0} y={0} onClose={onClose} onOpenInSlicer={noop} onDelete={noop} inQueue={false} onToggleQueue={noop} printed={false}
        onTogglePrintStatus={noop} fileId="1" currentName="a.3mf" onRename={async () => {}} bundleActions={{ onCreate, onRemove: undefined, onAddTo: undefined }} />
    </LanguageProvider>);
    expect(screen.queryByRole('menuitem', { name: de.bundleAddTo })).toBeNull();
    expect(screen.queryByRole('menuitem', { name: de.bundleRemoveFrom })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: de.modelMenuBundle }));
    fireEvent.click(screen.getByRole('menuitem', { name: de.bundleMake }));
    expect(onCreate).toHaveBeenCalledOnce();
    expect(onClose).toHaveBeenCalled();
  });

  it('shows no bundle entry when no action applies', () => {
    fileMenu({});
    for (const label of [de.bundleMake, de.bundleAddTo, de.bundleRemoveFrom]) expect(screen.queryByRole('button', { name: label })).toBeNull();
  });
});

describe('bundle card context menu', () => {
  const props = {
    x: 0, y: 0, count: 3, allPrinted: false, allFavorite: false, queueChoice: false, canDelete: true, onClose: noop,
    onEdit: vi.fn(), onTogglePrinted: vi.fn(), onQueueAll: vi.fn(), onToggleFavorite: vi.fn(), onDissolve: vi.fn(), onDelete: vi.fn(),
  };
  const menu = (extra: Partial<typeof props> = {}) => render(<LanguageProvider><BundleContextMenu {...props} {...extra} /></LanguageProvider>);

  it('names the number of models in the entries that work on all of them and focuses the first', () => {
    menu();
    expect(screen.getByRole('button', { name: 'Alle 3 als gedruckt markieren' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Alle 3 zur Warteschlange hinzufügen' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Alle 3 als Favoriten markieren' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.bundleEdit })).toHaveFocus();
    expect(screen.getByRole('button', { name: de.bundleEdit })).toHaveClass('block');
  });

  it('offers "Open in slicer" for all members, and only where a slicer can be opened', () => {
    const onOpenInSlicer = vi.fn();
    const { unmount } = menu();
    expect(screen.queryByRole('button', { name: de.viewerOpenSlicer })).toBeNull();
    unmount();
    menu({ onOpenInSlicer } as Partial<typeof props>);
    fireEvent.click(screen.getByRole('button', { name: de.viewerOpenSlicer }));
    expect(onOpenInSlicer).toHaveBeenCalledOnce();
  });

  it('turns the entries around when every member already has the state', () => {
    menu({ allPrinted: true, allFavorite: true });
    expect(screen.getByRole('button', { name: 'Alle 3 als nicht gedruckt markieren' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Alle 3 aus den Favoriten nehmen' })).toBeInTheDocument();
  });

  it('asks which variant instead of queueing all, and leaves out the delete entry without the right to delete', () => {
    menu({ queueChoice: true, canDelete: false });
    expect(screen.queryByRole('button', { name: 'Alle 3 zur Warteschlange hinzufügen' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: de.bundleQueueOpen }));
    expect(props.onQueueAll).toHaveBeenCalledOnce();
    expect(screen.queryByRole('button', { name: de.bundleDeleteEntry })).toBeNull();
    expect(screen.getByRole('button', { name: de.bundleDissolve })).toBeInTheDocument();
  });

  it('offers "Move to" for the whole bundle only when moving is possible', () => {
    const onMove = vi.fn();
    menu();
    expect(screen.queryByRole('button', { name: de.moveContextLabel })).toBeNull();
    cleanup();
    menu({ onMove } as never);
    fireEvent.click(screen.getByRole('button', { name: de.moveContextLabel }));
    expect(onMove).toHaveBeenCalledOnce();
  });

  it('adds the members to a chosen collection and closes', async () => {
    const onCollection = vi.fn(async () => {});
    const onClose = vi.fn();
    menu({ onClose, organize: { collections: [{ id: 'c1', name: 'Garten' }, { id: 'c2', name: 'Winter' }], onCollection, onLicense: vi.fn(async () => {}) } } as never);
    fireEvent.click(screen.getByRole('button', { name: de.addToCollectionLabel }));
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Winter' })); });
    expect(onCollection).toHaveBeenCalledWith('c2');
    expect(onClose).toHaveBeenCalled();
  });

  it('shows a failure of the collection step without closing, and opens the license editor', async () => {
    const onCollection = vi.fn(async () => { throw new Error('boom'); });
    const onClose = vi.fn();
    menu({ onClose, organize: { collections: [{ id: 'c1', name: 'Garten' }], onCollection, onLicense: vi.fn(async () => {}) } } as never);
    fireEvent.click(screen.getByRole('button', { name: de.addToCollectionLabel }));
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Garten' })); });
    expect(screen.getByRole('alert')).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: de.cancel }));
    fireEvent.click(screen.getByRole('button', { name: de.licenseSet }));
    expect(screen.getByRole('button', { name: de.licenseSave })).toBeInTheDocument();
  });

  it('offers no collection entry without collections and none of the new entries without the organize actions', () => {
    menu();
    expect(screen.queryByRole('button', { name: de.addToCollectionLabel })).toBeNull();
    expect(screen.queryByRole('button', { name: de.licenseSet })).toBeNull();
    cleanup();
    menu({ organize: { collections: [], onCollection: vi.fn(), onLicense: vi.fn() } } as never);
    expect(screen.queryByRole('button', { name: de.addToCollectionLabel })).toBeNull();
    expect(screen.getByRole('button', { name: de.licenseSet })).toBeInTheDocument();
  });

  it('keeps the menu open while a license is picked from the dropdown in the page body, then saves it', async () => {
    const onLicense = vi.fn(async () => {});
    const onClose = vi.fn();
    menu({ onClose, organize: { collections: [], onCollection: vi.fn(), onLicense } } as never);
    fireEvent.click(screen.getByRole('button', { name: de.licenseSet }));
    fireEvent.click(screen.getByRole('combobox'));
    const option = within(screen.getByRole('listbox')).getAllByRole('option').find(o => o.getAttribute('data-value')) as HTMLElement;
    const code = option.getAttribute('data-value') as string;
    // The list is drawn in document.body: the full mouse sequence must not count as a click outside the menu.
    fireEvent.mouseDown(option); fireEvent.mouseUp(option); fireEvent.click(option);
    expect(onClose).not.toHaveBeenCalled();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: de.licenseSave })); });
    expect(onLicense).toHaveBeenCalledWith(code);
  });

  it('sets or clears the creator of all members from the bundle menu', async () => {
    const onCreator = vi.fn(async () => {});
    const onClose = vi.fn();
    menu({ onClose, organize: { collections: [], onCollection: vi.fn(), onLicense: vi.fn(), onCreator } } as never);
    fireEvent.click(screen.getByRole('button', { name: de.creatorSet }));
    fireEvent.change(screen.getByRole('textbox', { name: de.metaCreator }), { target: { value: 'Anna' } });
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: de.creatorSave })); });
    expect(onCreator).toHaveBeenCalledWith('Anna');
    expect(onClose).toHaveBeenCalled();
  });

  it('says when the move covers a larger selection and keeps quiet otherwise', () => {
    menu({ onMove: vi.fn(), selectionCount: 5 } as never);
    expect(screen.getByText('Verschieben, Sammlung und Lizenz gelten für alle 5 markierten Modelle.')).toBeInTheDocument();
    cleanup();
    menu({ onMove: vi.fn() } as never);
    expect(screen.queryByText(/markierten Modelle/)).toBeNull();
  });

  it('runs the action of the clicked entry', () => {
    menu();
    fireEvent.click(screen.getByRole('button', { name: de.bundleDissolve }));
    expect(props.onDissolve).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole('button', { name: de.bundleDeleteEntry }));
    expect(props.onDelete).toHaveBeenCalledOnce();
  });
});

describe('selection bar, bundle entries', () => {
  const actions = (extra: Partial<BulkBundleActions> = {}): BulkBundleActions => ({
    canCreate: true, canAddTo: true, canRemove: true, canDissolve: true, canEdit: true,
    onCreate: vi.fn(), onAddTo: vi.fn(), onRemove: vi.fn(), onDissolve: vi.fn(), onEdit: vi.fn(), ...extra,
  });
  function bar(bundleActions?: BulkBundleActions) {
    return render(<LanguageProvider>
      <BulkActionToolbar selectedCount={2} confirmBulkDelete={false} onConfirmBulkDeleteChange={noop} onSelectAllVisible={noop} onClearSelection={noop}
        onBulkAddToQueue={noop} addToCollectionMenuOpen={false} onAddToCollectionMenuOpenChange={noop} collections={[]} onBulkAddToCollection={noop}
        activeCollection={null} onBulkRemoveFromCollection={noop} onBulkSetPrintStatus={noop} onBulkDelete={noop} addTagMenuOpen={false}
        onAddTagMenuOpenChange={noop} allTags={[]} tagsInAllSelection={[]} tagDraft="" onTagDraftChange={noop} onSubmitBulkAddTag={noop}
        removeTagMenuOpen={false} onRemoveTagMenuOpenChange={noop} tagsInSelection={[]} onBulkRemoveTag={noop} bundleActions={bundleActions} />
    </LanguageProvider>);
  }

  it('shows no bundle entry without bundle actions', () => {
    bar();
    const trigger = screen.getByRole('button', { name: 'Bündel' });
    expect(trigger).toBeDisabled();
    expect(trigger).toHaveAttribute('title', de.bulkGroupEmpty);
    fireEvent.click(trigger);
    expect(screen.queryByRole('menu', { name: 'Bündel' })).toBeNull();
  });

  it('lists the entries that apply and passes the "More" button as the place focus returns to', () => {
    const a = actions();
    bar(a);
    clickBulkMore(de.bundleMake);
    const more = screen.getByRole('button', { name: 'Bündel' });
    expect(a.onCreate).toHaveBeenCalledWith(more);
    clickBulkMore(de.bundleAddTo);
    expect(a.onAddTo).toHaveBeenCalledWith(more);
    clickBulkMore(de.bundleEdit);
    expect(a.onEdit).toHaveBeenCalledWith(more);
    clickBulkMore(de.bundleRemoveFrom);
    expect(a.onRemove).toHaveBeenCalledOnce();
    clickBulkMore(de.bundleDissolve);
    expect(a.onDissolve).toHaveBeenCalledOnce();
  });

  it('hides what does not apply and disables "Bundle …" with the reason when no model is selected', () => {
    bar(actions({ canCreate: false, canAddTo: false, canRemove: false, canDissolve: false, canEdit: false }));
    const menu = openBulkMore('Bündel');
    const make = within(menu).getByRole('menuitem', { name: de.bundleMake });
    expect(make).toBeDisabled();
    expect(make).toHaveAttribute('title', de.bundleDlgNeedOne);
    for (const label of [de.bundleAddTo, de.bundleEdit, de.bundleRemoveFrom, de.bundleDissolve]) {
      expect(within(menu).queryByRole('menuitem', { name: label })).toBeNull();
    }
  });
});

describe('SelectionAnnouncer', () => {
  const announcer = () => document.querySelector('[data-selection-announcer]') as HTMLElement;
  const wrap = (count: number, bundleCount?: number) => <LanguageProvider><SelectionAnnouncer count={count} bundleCount={bundleCount} /></LanguageProvider>;

  it('names the bundles next to the models', () => {
    const view = render(wrap(0));
    view.rerender(wrap(7, 2));
    expect(announcer()).toHaveTextContent('2 Bündel, 7 Modelle ausgewählt');
  });

  it('says it again when only the number of bundles changed', () => {
    const view = render(wrap(0));
    view.rerender(wrap(7, 2));
    view.rerender(wrap(7, 1));
    expect(announcer()).toHaveTextContent('1 Bündel, 7 Modelle ausgewählt');
  });

  it('keeps the old wording without bundles', () => {
    const view = render(wrap(0));
    view.rerender(wrap(3, 0));
    expect(announcer()).toHaveTextContent('3 Modelle ausgewählt');
    act(() => { view.rerender(wrap(0, 0)); });
    expect(announcer()).toHaveTextContent(de.selectionCleared);
  });
});
