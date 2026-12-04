import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { UiDensityProvider } from '../hooks/UiDensityContext';
import { ModelLayoutProvider } from '../hooks/ModelLayoutContext';
import { TrashView } from './TrashView';
import { makeModelFile } from '../test/factories';
import type { ModelFile } from '../types';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn().mockResolvedValue(false) }));
vi.mock('./ModelPreview', () => ({ ModelPreview: () => null }));
vi.mock('../lib/api/files', () => ({ listFileImages: vi.fn().mockResolvedValue([]) }));
beforeEach(() => {
  localStorage.clear(); localStorage.setItem('3mf-katalog-language', 'de');
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({ top: 0, left: 0, width: 800, height: 100, right: 800, bottom: 100 } as DOMRect);
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

const T1 = '2026-10-04T10:00:00Z';
const gone = makeModelFile({ id: 'g', name: 'Weg.3mf', deletedAt: T1 });
const other = makeModelFile({ id: 'o', name: 'Anderes.3mf', deletedAt: T1 });
type Failed = { id: string; reason?: string }[];

function tree(trashModels: ModelFile[], failed: Failed) {
  return <LanguageProvider><UiDensityProvider><ModelLayoutProvider>
    <TrashView trashModels={trashModels} selectedId={null} onSelect={vi.fn()} view="grid" confirmEmptyTrash={false}
      onConfirmEmptyTrashChange={vi.fn()} onEmptyTrash={vi.fn()} onRestore={vi.fn()}
      onRestoreAll={() => Promise.resolve({ failed })}
      onDeletePermanently={vi.fn()} displayPreference="thumbnail" />
  </ModelLayoutProvider></UiDensityProvider></LanguageProvider>;
}
async function restoreAll() {
  await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Alle wiederherstellen' })); });
}

describe('trash entries that could not be restored (Fix #120)', () => {
  it('names the entry and the reason, points to "Endgültig löschen" and has no remove button of its own', async () => {
    render(tree([gone, other], [{ id: 'g', reason: 'source_missing' }]));
    await restoreAll();
    const notice = screen.getByRole('region', { name: '1 Eintrag konnte nicht wiederhergestellt werden:' });
    expect(within(notice).getByText(/Weg\.3mf/)).toBeVisible();
    expect(within(notice).getByText(/Datei fehlt im Papierkorb/)).toBeVisible();
    expect(within(notice).getByText(/„Endgültig löschen“.*Begleitdateien/)).toBeVisible();
    expect(within(notice).queryByRole('button')).toBeNull();
  });
  it('says the way out once for many entries without their file, not once per entry', async () => {
    const three = ['a', 'b', 'c'].map(id => makeModelFile({ id, name: `${id}.3mf`, deletedAt: T1 }));
    render(tree(three, three.map(model => ({ id: model.id, reason: 'source_missing' }))));
    await restoreAll();
    const notice = screen.getByRole('region', { name: '3 Einträge konnten nicht wiederhergestellt werden:' });
    expect(within(notice).getAllByText(/Datei fehlt im Papierkorb/)).toHaveLength(3);
    expect(notice.textContent!.match(/Begleitdateien/g)).toHaveLength(1);
  });
  it('gives no hint for other reasons and shows nothing for entries that are gone from the trash', async () => {
    render(tree([gone, other], [{ id: 'g', reason: 'sensitive_path' }, { id: 'weg-schon', reason: 'source_missing' }]));
    await restoreAll();
    const notice = screen.getByRole('region', { name: '1 Eintrag konnte nicht wiederhergestellt werden:' });
    expect(notice).not.toHaveTextContent('Endgültig löschen');
  });
  it('shows no notice without failures', async () => {
    render(tree([gone, other], []));
    await restoreAll();
    expect(screen.queryByRole('region')).toBeNull();
  });
  it('forgets a failed entry that is restored one by one and does not show it again when trashed anew', async () => {
    const { rerender } = render(tree([gone, other], [{ id: 'g', reason: 'source_missing' }]));
    await restoreAll();
    expect(screen.getByRole('region')).toBeVisible();
    // Restored individually: it leaves the trash, the notice goes.
    rerender(tree([other], [{ id: 'g', reason: 'source_missing' }]));
    expect(screen.queryByRole('region')).toBeNull();
    // Trashed again (new deletion time, even with the same id): no old notice comes back.
    rerender(tree([{ ...gone, deletedAt: '2026-10-05T09:00:00Z' }, other], [{ id: 'g', reason: 'source_missing' }]));
    expect(screen.queryByRole('region')).toBeNull();
  });
  it('keeps a long list of failures inside a bounded, scrollable region within the scrolling content', async () => {
    const many = Array.from({ length: 50 }, (_, index) => makeModelFile({ id: `m${index}`, name: `Datei-${index}.3mf`, deletedAt: T1 }));
    render(tree(many, many.map(model => ({ id: model.id, reason: 'source_missing' }))));
    await restoreAll();
    const notice = screen.getByRole('region', { name: '50 Einträge konnten nicht wiederhergestellt werden:' });
    expect(notice.className).toMatch(/max-h-/);
    expect(notice.className).toMatch(/overflow-y-auto/);
    // It sits inside the scrolling content, so the model list stays reachable below it.
    expect(notice.parentElement!.className).toMatch(/overflow-y-auto/);
    expect(notice.parentElement!.className).toMatch(/flex-1/);
    expect(within(notice).getAllByRole('listitem')).toHaveLength(50);
  });
});

describe('a single restore that is refused (N20042)', () => {
  it('shows the message of the refused restore in the trash view', async () => {
    const onRestore = vi.fn().mockRejectedValue({ message: 'trashFileMissing', expected: true });
    render(<LanguageProvider><UiDensityProvider><ModelLayoutProvider>
      <TrashView trashModels={[gone, other]} selectedId="g" onSelect={vi.fn()} view="grid" confirmEmptyTrash={false}
        onConfirmEmptyTrashChange={vi.fn()} onEmptyTrash={vi.fn()} onRestore={onRestore}
        onDeletePermanently={vi.fn()} displayPreference="thumbnail" />
    </ModelLayoutProvider></UiDensityProvider></LanguageProvider>);
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: /Wiederherstellen/ })); });
    expect(onRestore).toHaveBeenCalledWith('g');
    expect(screen.getByRole('alert')).toHaveTextContent('Die Datei fehlt im Papierkorb. Wähle „Endgültig löschen“');
  });
});
