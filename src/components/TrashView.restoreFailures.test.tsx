import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { UiDensityProvider } from '../hooks/UiDensityContext';
import { ModelLayoutProvider } from '../hooks/ModelLayoutContext';
import { TrashView } from './TrashView';
import { makeModelFile } from '../test/factories';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn().mockResolvedValue(false) }));
vi.mock('./ModelPreview', () => ({ ModelPreview: () => null }));
vi.mock('../lib/api/files', () => ({ listFileImages: vi.fn().mockResolvedValue([]) }));
beforeEach(() => {
  localStorage.clear(); localStorage.setItem('3mf-katalog-language', 'de');
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({ top: 0, left: 0, width: 800, height: 100, right: 800, bottom: 100 } as DOMRect);
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

const gone = makeModelFile({ id: 'g', name: 'Weg.3mf', deletedAt: '2026-10-04T10:00:00Z' });
const other = makeModelFile({ id: 'o', name: 'Anderes.3mf', deletedAt: '2026-10-04T10:00:00Z' });

function show(restoreFailures: { id: string; reason?: string }[], onDeletePermanently = vi.fn()) {
  render(<LanguageProvider><UiDensityProvider><ModelLayoutProvider>
    <TrashView trashModels={[gone, other]} selectedId={null} onSelect={vi.fn()} view="grid" confirmEmptyTrash={false}
      onConfirmEmptyTrashChange={vi.fn()} onEmptyTrash={vi.fn()} onRestore={vi.fn()} onRestoreAll={vi.fn()}
      onDeletePermanently={onDeletePermanently} displayPreference="thumbnail" restoreFailures={restoreFailures} />
  </ModelLayoutProvider></UiDensityProvider></LanguageProvider>);
  return onDeletePermanently;
}

describe('trash entries that could not be restored (Fix #120)', () => {
  it('names the entry and the reason and removes exactly that entry on request', () => {
    const remove = show([{ id: 'g', reason: 'source_missing' }]);
    const notice = screen.getByRole('alert');
    expect(within(notice).getByText('1 Eintrag konnte nicht wiederhergestellt werden:')).toBeVisible();
    expect(within(notice).getByText(/Weg\.3mf/)).toBeVisible();
    expect(within(notice).getByText(/Datei fehlt auf der Festplatte/)).toBeVisible();
    fireEvent.click(within(notice).getByRole('button', { name: 'Eintrag „Weg.3mf“ entfernen' }));
    expect(remove).toHaveBeenCalledTimes(1);
    expect(remove).toHaveBeenCalledWith('g');
  });
  it('offers no removal for other reasons and shows nothing for entries that are gone from the trash', () => {
    show([{ id: 'g', reason: 'sensitive_path' }, { id: 'weg-schon', reason: 'source_missing' }]);
    const notice = screen.getByRole('alert');
    expect(within(notice).getByText('1 Eintrag konnte nicht wiederhergestellt werden:')).toBeVisible();
    expect(within(notice).queryByRole('button')).toBeNull();
  });
  it('shows no notice without failures', () => {
    show([]);
    expect(screen.queryByRole('alert')).toBeNull();
  });
});
