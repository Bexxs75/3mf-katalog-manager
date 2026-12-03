import { describe, expect, it, vi, beforeEach } from 'vitest';
import { de } from '../i18n/de';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { LanguageProviderWithDiagnostics as Provider } from '../test/renderWithDiagnostics';
import { FolderTree as FolderTreeComponent } from './FolderTree';
import { useFolderExpansion } from '../hooks/useFolderExpansion';
function FolderTree(props: Omit<Parameters<typeof FolderTreeComponent>[0], 'expansion'>) {
  return <FolderTreeComponent {...props} expansion={useFolderExpansion()} />;
}
import { CatalogResetSection } from './CatalogResetSection';
import { BulkActionToolbar } from './BulkActionToolbar';
import { clickBulkMore } from '../test/bulkBar';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));
beforeEach(() => vi.mocked(invoke).mockReset());
const folders = [{ id: '1', name: 'Parts', path: '/parts', parentId: null, count: 4 }];

describe('folder catalog removal', () => {
  it('opens with Shift+F10, loads counts, removes and selects All models', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ name: 'Parts', subfolderCount: 2, modelCount: 4 }).mockResolvedValueOnce({ modelCount: 4, folderCount: 3 });
    const onRemoved = vi.fn(); const onSelect = vi.fn();
    render(<Provider><FolderTree folders={folders} totalModelCount={4} activeFolderId="1" onSelect={onSelect} onRemoved={onRemoved} /></Provider>);
    const row = screen.getByText('Parts').closest('[tabindex]')!;
    (row as HTMLElement).focus();
    fireEvent.keyDown(row, { key: 'F10', shiftKey: true });
    fireEvent.click(screen.getByRole('menuitem', { name: 'Aus Katalog entfernen' }));
    expect(await screen.findByText('der Ordner „Parts“ mit 2 Unterordnern')).toBeTruthy();
    expect(screen.getByTestId('folder-remove-models')).toHaveTextContent('4 Modelle samt Tags, Druckprotokoll und Sammlungszuordnungen');
    fireEvent.click(screen.getByRole('button', { name: 'Aus Katalog entfernen' }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('remove_folder_from_catalog', { folderId: '1' }));
    await waitFor(() => expect(onRemoved).toHaveBeenCalledOnce());
    expect(onSelect).toHaveBeenCalledWith('all');
    expect(document.activeElement).toBe(screen.getByRole('button', { name: /^Alle Modelle/ }));
  });
  it('shows the translated expected storage-location error without Report problem', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ name: 'Parts', subfolderCount: 0, modelCount: 4 }).mockRejectedValueOnce({ expected: true, message: 'catalogBaseDirProtected' });
    render(<Provider><FolderTree folders={folders} totalModelCount={4} activeFolderId="all" onSelect={() => {}} onRemoved={() => {}} /></Provider>);
    fireEvent.contextMenu(screen.getByText('Parts'));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Aus Katalog entfernen' }));
    await screen.findByRole('dialog');
    await screen.findByTestId('folder-remove-models');
    fireEvent.click(screen.getByRole('button', { name: 'Aus Katalog entfernen' }));
    expect(await screen.findByText(/Das ist der Speicherort des Katalogs/)).toBeTruthy();
    expect(screen.queryByText('Problem melden')).toBeNull();
  });
  it('Escape closes the dialog and restores focus to the folder', async () => {
    vi.mocked(invoke).mockResolvedValue({ name: 'Parts', subfolderCount: 0, modelCount: 4 });
    render(<Provider><FolderTree folders={folders} totalModelCount={4} activeFolderId="all" onSelect={() => {}} /></Provider>);
    const row = screen.getByText('Parts').closest('[tabindex]')!;
    fireEvent.contextMenu(row);
    fireEvent.click(screen.getByRole('menuitem', { name: 'Aus Katalog entfernen' }));
    await screen.findByTestId('folder-remove-models');
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(row);
  });
});

describe('reset catalog', () => {
  it('focuses Cancel, exports, and resets only on confirmation', async () => {
    vi.mocked(invoke).mockResolvedValue({ modelCount: 4, folderCount: 2 });
    const onExport = vi.fn().mockResolvedValue(true); const onReset = vi.fn();
    render(<Provider><CatalogResetSection modelCount={4} folderCount={2} onExport={onExport} onReset={onReset} /></Provider>);
    fireEvent.click(screen.getByText('Katalog zurücksetzen …'));
    expect(document.activeElement).toBe(screen.getByText('Abbrechen'));
    expect(screen.getByText(/4 Modelle, 2 Ordner/)).toBeTruthy();
    expect(invoke).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText('Erst sichern …'));
    expect(await screen.findByText('Gesichert')).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: de.resetConfirm }));
    await waitFor(() => expect(onReset).toHaveBeenCalledOnce());
    expect(invoke).toHaveBeenCalledWith('reset_catalog');
  });
  it('does not claim a cancelled backup succeeded', async () => {
    const onExport = vi.fn().mockResolvedValue(false);
    render(<Provider><CatalogResetSection modelCount={0} folderCount={0} onExport={onExport} onReset={() => {}} /></Provider>);
    fireEvent.click(screen.getByText('Katalog zurücksetzen …'));
    fireEvent.click(screen.getByText('Erst sichern …'));
    await waitFor(() => expect(screen.getByText('Erst sichern …')).not.toBeDisabled());
    expect(screen.queryByText('Gesichert')).toBeNull();
  });
});

function renderRemovalToolbar(selectedCount: number) {
  const noop = () => {}; const onRemove = vi.fn().mockResolvedValue(undefined);
  render(<Provider><BulkActionToolbar selectedCount={selectedCount} confirmBulkDelete={false} onConfirmBulkDeleteChange={noop}
    onSelectAllVisible={noop} onClearSelection={noop} onBulkAddToQueue={noop} addToCollectionMenuOpen={false}
    onAddToCollectionMenuOpenChange={noop} collections={[]} onBulkAddToCollection={noop} activeCollection={null}
    onBulkRemoveFromCollection={noop} onBulkSetPrintStatus={noop} onBulkDelete={noop} onBulkRemove={onRemove}
    allTags={[]} tagsInAllSelection={[]} addTagMenuOpen={false} onAddTagMenuOpenChange={noop} tagDraft="" onTagDraftChange={noop} onSubmitBulkAddTag={noop}
    removeTagMenuOpen={false} onRemoveTagMenuOpenChange={noop} tagsInSelection={[]} onBulkRemoveTag={noop} /></Provider>);
  clickBulkMore('Aus Katalog entfernen');
  return onRemove;
}

it('bulk toolbar confirms removal and calls its removal action', async () => {
  const onRemove = renderRemovalToolbar(3);
  expect(screen.getByTestId('bulk-remove-question')).toHaveTextContent('3 Modelle aus dem Katalog entfernen?');
  expect(screen.getByTestId('bulk-delete-count')).toHaveTextContent(/^3$/);
  expect(screen.getByText(de.removeModelHint)).toBeTruthy();
  expect(screen.queryByRole('checkbox')).toBeNull();
  fireEvent.click(screen.getByText('Entfernen'));
  expect(onRemove).toHaveBeenCalledOnce();
});

it('bulk toolbar removal of 20 models needs the extra tick (issue #100)', async () => {
  const onRemove = renderRemovalToolbar(20);
  const remove = screen.getByRole('button', { name: 'Entfernen' });
  expect(remove).toBeDisabled();
  fireEvent.click(remove);
  expect(onRemove).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('checkbox', { name: 'Ja, alle 20 Modelle aus dem Katalog entfernen' }));
  fireEvent.click(remove);
  await waitFor(() => expect(onRemove).toHaveBeenCalledOnce());
});

it('the removal hint says the entry waits 7 days in the trash with its data and that the disk stays unchanged (issue #104)', () => {
  expect(de.removeModelHint).toMatch(/7 Tage im Papierkorb/);
  expect(de.removeModelHint).toMatch(/Tags, Sammlungen und Druckprotokoll wiederherstellen/);
  expect(de.removeModelHint).toMatch(/Festplatte bleibt alles unverändert/);
  expect(de.removeModelHint).not.toMatch(/gehen verloren/);
});

describe('folder catalog removal safeguard (issue #100)', () => {
  async function openFolderRemoval(modelCount: number) {
    vi.mocked(invoke).mockResolvedValueOnce({ name: 'Parts', subfolderCount: 0, modelCount }).mockResolvedValueOnce({ modelCount, folderCount: 1 });
    render(<Provider><FolderTree folders={folders} totalModelCount={modelCount} activeFolderId="all" onSelect={() => {}} onRemoved={() => {}} /></Provider>);
    fireEvent.contextMenu(screen.getByText('Parts'));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Aus Katalog entfernen' }));
    await screen.findByTestId('folder-remove-models');
    return screen.getByRole('button', { name: 'Aus Katalog entfernen' });
  }
  it('highlights the count and warns what is lost; below 20 no tick', async () => {
    const remove = await openFolderRemoval(19);
    expect(screen.getByTestId('bulk-delete-count')).toHaveTextContent(/^19$/);
    expect(screen.getByText(de.removeModelHint)).toBeTruthy();
    expect(screen.queryByRole('checkbox')).toBeNull();
    fireEvent.click(remove);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('remove_folder_from_catalog', { folderId: '1' }));
  });
  it('hands the ids of the models that went to the trash on, so "Undo" can bring them back (issue #104)', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ name: 'Parts', subfolderCount: 0, modelCount: 2 }).mockResolvedValueOnce({ modelCount: 2, folderCount: 1, fileIds: ['5', '6'] });
    const onRemoved = vi.fn();
    render(<Provider><FolderTree folders={folders} totalModelCount={2} activeFolderId="all" onSelect={() => {}} onRemoved={onRemoved} /></Provider>);
    fireEvent.contextMenu(screen.getByText('Parts'));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Aus Katalog entfernen' }));
    await screen.findByTestId('folder-remove-models');
    fireEvent.click(screen.getByRole('button', { name: 'Aus Katalog entfernen' }));
    await waitFor(() => expect(onRemoved).toHaveBeenCalledWith(['5', '6']));
  });
  it('from 20 models on removes only after the extra tick', async () => {
    const remove = await openFolderRemoval(20);
    expect(remove).toBeDisabled();
    fireEvent.click(remove);
    expect(invoke).not.toHaveBeenCalledWith('remove_folder_from_catalog', expect.anything());
    fireEvent.click(screen.getByRole('checkbox', { name: 'Ja, alle 20 Modelle aus dem Katalog entfernen' }));
    fireEvent.click(remove);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('remove_folder_from_catalog', { folderId: '1' }));
  });
});


it('folder activation does not reach catalog-wide selection shortcuts', () => {
  const globalKey = vi.fn();
  document.addEventListener('keydown', globalKey);
  try {
    render(<Provider><FolderTree folders={folders} totalModelCount={4} activeFolderId="all" onSelect={() => {}} /></Provider>);
    fireEvent.keyDown(screen.getByText('Parts').closest('[tabindex]')!, { key: ' ' });
    expect(globalKey).not.toHaveBeenCalled();
  } finally { document.removeEventListener('keydown', globalKey); }
});
