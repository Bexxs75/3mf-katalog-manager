import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { UiDensityProvider } from '../hooks/UiDensityContext';
import { ModelLayoutProvider } from '../hooks/ModelLayoutContext';
import { TrashView } from './TrashView';
import { makeModelFile } from '../test/factories';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { fr } from '../i18n/fr';
import { es } from '../i18n/es';

// Issue #104: an entry that was only removed from the catalog has no trash copy; its file still lies on disk.
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn().mockResolvedValue(false) }));
vi.mock('./ModelPreview', () => ({ ModelPreview: () => null }));
vi.mock('../lib/api/files', () => ({ listFileImages: vi.fn().mockResolvedValue([]) }));
beforeEach(() => {
  localStorage.clear(); localStorage.setItem('3mf-katalog-language', 'de');
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({ top: 0, left: 0, width: 800, height: 100, right: 800, bottom: 100 } as DOMRect);
});
afterEach(() => vi.restoreAllMocks());

const removed = makeModelFile({ id: 'r1', name: 'Removed.3mf', deletedAt: '2026-12-01T10:00:00Z', keptOnDisk: true });
const trashed = makeModelFile({ id: 't1', name: 'Trashed.3mf', deletedAt: '2026-12-01T10:00:00Z' });

function trash(selectedId: string, handlers: { onRestore?: () => void; onDeletePermanently?: () => void } = {}) {
  return render(<LanguageProvider><UiDensityProvider><ModelLayoutProvider>
    <TrashView trashModels={[removed, trashed]} selectedId={selectedId} onSelect={vi.fn()} view="grid" confirmEmptyTrash={false}
      onConfirmEmptyTrashChange={vi.fn()} onEmptyTrash={vi.fn()} onRestore={handlers.onRestore ?? vi.fn()}
      onDeletePermanently={handlers.onDeletePermanently ?? vi.fn()} displayPreference="thumbnail" />
  </ModelLayoutProvider></UiDensityProvider></LanguageProvider>);
}

describe('trash entry that was only removed from the catalog', () => {
  it('says the file stays on disk and names the action as dropping the entry only', () => {
    trash('r1');
    expect(document.querySelector('[data-kept-on-disk]')).toHaveTextContent(de.trashKeptOnDiskHint);
    expect(screen.getByRole('button', { name: 'Endgültig aus dem Katalog streichen (Datei bleibt auf der Platte)' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Endgültig löschen' })).toBeNull();
  });

  it('restoring and dropping go through the same handlers as every trash entry', () => {
    const onRestore = vi.fn(); const onDeletePermanently = vi.fn();
    trash('r1', { onRestore, onDeletePermanently });
    fireEvent.click(screen.getByRole('button', { name: de.restoreLabel }));
    fireEvent.click(screen.getByRole('button', { name: de.trashDropEntryLabel }));
    expect(onRestore).toHaveBeenCalledOnce();
    expect(onDeletePermanently).toHaveBeenCalledOnce();
  });

  // Counter-check: an entry with a trash copy keeps the old wording and shows no hint.
  it('leaves a normally trashed entry unmarked, with the plain "Delete permanently"', () => {
    trash('t1');
    expect(document.querySelector('[data-kept-on-disk]')).toBeNull();
    expect(screen.getByRole('button', { name: 'Endgültig löschen' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: de.trashDropEntryLabel })).toBeNull();
  });

  it('asks before deleting an entry for good, and cancelling changes nothing', () => {
    const onDeletePermanently = vi.fn();
    trash('t1', { onDeletePermanently });
    fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
    expect(onDeletePermanently).not.toHaveBeenCalled();
    expect(screen.getByRole('alert')).toHaveTextContent('Endgültig löschen? Das lässt sich nicht rückgängig machen.');
    fireEvent.click(screen.getByRole('button', { name: 'Abbrechen' }));
    expect(onDeletePermanently).not.toHaveBeenCalled();
    expect(screen.queryByRole('alert')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
    fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
    expect(onDeletePermanently).toHaveBeenCalledOnce();
  });

  it('has the new texts in every language', () => {
    for (const texts of [de, en, fr, es]) {
      for (const key of ['trashKeptOnDiskHint', 'trashDropEntryLabel', 'webFileDropEntry', 'webRemoveFolderHint', 'removeCatalogTickLabelFinal'] as const) {
        expect(texts[key]).toBeTruthy();
      }
      expect(texts.catalogRemovedDone.one).toContain('{count}');
      expect(texts.catalogRemovedDone.other).toContain('{count}');
    }
    expect(en.trashDropEntryLabel).toMatch(/file stays on disk/);
  });
});
