import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
import { WebImport } from './WebImport';
import { Header } from './Header';
import { WebAuthGate } from './WebAuthGate';
import { LanguageProvider } from '../i18n/LanguageContext';
import { de } from '../i18n/de';
import * as session from '../lib/webSession';
class Events {
  static latest: Events;
  handlers = new Map<string, (event: MessageEvent) => void>();
  constructor() { Events.latest = this; }
  close() {} addEventListener(name: string, fn: (event: MessageEvent) => void) { this.handlers.set(name, fn); }
  emit(value: unknown) { this.handlers.get('import-progress')?.({ data: JSON.stringify(value) } as MessageEvent); }
}
afterEach(() => { cleanup(); session.authenticationFailed(401); vi.unstubAllGlobals(); });
async function start(uploadable: boolean) {
  vi.stubGlobal('EventSource', Events);
  vi.stubGlobal('fetch', vi.fn(async (url: string) => Response.json(url === '/api/session'
    ? { authenticated: true, writable: true, uploadable, csrfToken: 'csrf', mustChangePassword: false } : [])));
  await session.getSession();
  render(<LanguageProvider><WebImport open onClose={() => {}} onImported={() => {}} /></LanguageProvider>);
}
it('hides the entire upload surface without uploadable even when writable', async () => {
  await start(false); expect(screen.queryByRole('dialog')).toBeNull(); expect(document.querySelector('input[type=file]')).toBeNull();
});
it('uses the browser file chooser and rejects unsupported archives and dropped directories visibly', async () => {
  await start(true);
  const input = await screen.findByLabelText(de.webUploadChoose);
  expect(input).toHaveAttribute('multiple'); expect(input).toHaveAttribute('accept', '.3mf,.stl,.obj,.stp,.step,.gcode,.bgcode,.ctb,.cbddlp,.goo,.pwmx,.pwms,.sl1,.zip,.7z,.tar,.tgz,.tbz2,.txz,.tzst,.gz,.bz2,.xz,.zst');
  expect(screen.getByText(/ZIP.*7z.*tar/)).toBeVisible();
  fireEvent.change(input, { target: { files: [new File(['a'], 'archive.rar')] } });
  expect(screen.getByText(de.webUploadArchives)).toBeVisible();
  fireEvent.drop(screen.getByTestId('web-upload-drop'), { dataTransfer: { items: [{ kind: 'file', webkitGetAsEntry: () => ({ isDirectory: true }) }], files: [] } });
  expect(screen.getByRole('alert')).toHaveTextContent(de.webUploadFolders);
});
it('offers import only for uploaded entries and discard for duplicates and invalid files', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ snapshot: true, jobs: [], uploads: [
    { uploadId: 'a', name: 'ready.stl', state: 'uploaded', size: 12, time: 1, result: null },
    { uploadId: 'b', name: 'duplicate.stl', state: 'duplicate', size: 12, time: 1, result: null },
    { uploadId: 'c', name: 'invalid.stl', state: 'invalid', size: 12, time: 1, result: null },
  ] }));
  expect(screen.getAllByRole('button', { name: de.webUploadDiscard })).toHaveLength(3);
  expect(screen.getAllByRole('button', { name: de.webUploadImport })).toHaveLength(1);
});
it('shows partial results after cancellation and reloads the catalog once', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ jobId: 'job', state: 'cancelled', total: 2, done: 1, current: null, kind: null, files: [
    { uploadId: 'a', name: 'done.stl', state: 'imported', fileId: '1', existingFileId: null, kind: null },
    { uploadId: 'b', name: 'waiting.stl', state: 'uploaded', fileId: null, existingFileId: null, kind: 'not_started' },
  ] }));
  await waitFor(() => expect(screen.getByRole('dialog', { name: de.webImportResultTitle })).toBeVisible());
  expect(screen.getByText('done.stl')).toBeVisible(); expect(screen.getByText('waiting.stl')).toBeVisible();
  expect(screen.getByText(de.webUploadPartial)).toBeVisible();
});
it('lists the models of an unpacked archive and how many files were skipped', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ jobId: 'job', state: 'completed', total: 4, done: 4, current: null, kind: null, files: [
    { uploadId: 'z', name: 'paket.zip', state: 'imported', fileId: null, existingFileId: null, kind: 'archive', models: 2, skipped: 3 },
    { uploadId: 'a', name: 'a.stl', state: 'imported', fileId: '1', existingFileId: null, kind: null },
    { uploadId: 'b', name: 'b.stl', state: 'imported', fileId: '2', existingFileId: null, kind: null },
    { uploadId: 'c', name: 'geheim.zip', state: 'invalid', fileId: null, existingFileId: null, kind: 'archive_encrypted' },
  ] }));
  const dialog = await screen.findByRole('dialog', { name: de.webImportResultTitle });
  expect(dialog).toHaveTextContent('2 Modelle übernommen, 3 Dateien übersprungen');
  expect(dialog).toHaveTextContent(de.webUploadArchiveEncrypted);
  // The archive row is a container: only the two models count as imported, 3 files are reported as skipped.
  const counts = dialog.querySelector('.import-counts')!;
  expect(counts.textContent).toContain(`2 ${de.impImported}`);
  expect(counts.textContent).toContain(de.webUploadSkipped.other.replace('{count}', '3'));
});
it('says why an archive stays in the open uploads', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ snapshot: true, jobs: [], uploads: [
    { uploadId: 'c', name: 'geheim.zip', state: 'invalid', size: 12, time: 1, result: { kind: 'archive_encrypted' } },
  ] }));
  expect(screen.getByText(de.webUploadArchiveEncrypted)).toBeVisible();
});
it('keeps a handled archive in the list: not importable, but discardable, with the models staying', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ snapshot: true, jobs: [], uploads: [
    { uploadId: 'z', name: 'paket.zip', state: 'imported', archive: true, size: 12, time: 1, result: null },
  ] }));
  expect(screen.getByText(de.webUploadArchiveImported)).toBeVisible();
  expect(screen.queryByRole('button', { name: de.webUploadImport })).toBeNull();
  expect(screen.getByRole('button', { name: de.webUploadDiscard })).toBeEnabled();
});
it('explains an archive handed back after a temporary failure and one with too many models', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ jobId: 'job', state: 'completed', total: 2, done: 2, current: null, kind: null, files: [
    { uploadId: 'a', name: 'knapp.zip', state: 'uploaded', fileId: null, existingFileId: null, kind: 'no_space' },
    { uploadId: 'b', name: 'viele.zip', state: 'invalid', fileId: null, existingFileId: null, kind: 'archive_too_many_models' },
  ] }));
  const dialog = await screen.findByRole('dialog', { name: de.webImportResultTitle });
  expect(dialog).toHaveTextContent(de.webUploadNoSpace);
  expect(dialog).toHaveTextContent(de.webUploadArchiveTooMany);
});
it('does not interrupt navigation with historical results from a reconnect snapshot', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ snapshot: true, jobs: [{ jobId: 'old', state: 'completed', current: null, total: 1, done: 1, files: [], kind: null }], uploads: [] }));
  expect(screen.queryByRole('dialog', { name: de.webImportResultTitle })).toBeNull();
  expect(screen.getByRole('button', { name: de.webUploadResults })).toBeVisible();
});

it('shows the import job progress as "x von y"', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ snapshot: true, jobs: [{ jobId: 'run', state: 'importing', current: 'b.stl', total: 5, done: 2, files: [], kind: null }], uploads: [] }));
  expect(screen.getByText(new RegExp(de.webUploadOf.replace('{done}', '2').replace('{total}', '5')))).toBeVisible();
});

it('shows the browser import entry only with permission and never offers native folder import', async () => {
  await start(false); cleanup();
  const open = vi.fn();
  render(<LanguageProvider><Header mainView="catalog" view="grid" sort="name" sortDirection="asc" count={0}
    onSortDirectionChange={() => {}} onViewChange={() => {}} onSortChange={() => {}} allFoldersCollapsed={false} onToggleAllFolders={() => {}}
    onCheckSourceFolders={() => {}} onImportFiles={open} onImportFolder={() => { throw new Error('native folder'); }} onImportFolderContents={() => { throw new Error('native contents'); }} /></LanguageProvider>);
  expect(screen.queryByRole('button', { name: de.webUploadTitle })).toBeNull();
  vi.stubGlobal('fetch', vi.fn(async () => Response.json({ authenticated: true, writable: true, uploadable: true, csrfToken: 'new', mustChangePassword: false })));
  await act(async () => { await session.getSession(); });
  fireEvent.click(screen.getByRole('button', { name: de.webUploadTitle })); expect(open).toHaveBeenCalledOnce();
  expect(screen.queryByText(de.importFolderOption)).toBeNull(); expect(screen.queryByText(de.importFolderContentsOption)).toBeNull();
});
it('explains interrupted uploads on the login screen after session expiry', async () => {
  vi.stubGlobal('fetch', vi.fn(async () => Response.json({ authenticated: true, writable: true, uploadable: true, csrfToken: 'new', mustChangePassword: false })));
  render(<LanguageProvider><WebAuthGate><div>Catalog content</div></WebAuthGate></LanguageProvider>);
  await screen.findByText('Catalog content');
  act(() => session.authenticationFailed(401));
  expect(screen.getByRole('alert')).toHaveTextContent(de.webUploadSessionEnded);
  expect(screen.getByRole('button', { name: de.webLogin })).toBeVisible();
});

it('names the existing model of a duplicate and says why a file is invalid', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ jobId: 'job', state: 'completed', total: 3, done: 3, current: null, kind: null, files: [
    { uploadId: 'a', name: 'kopie.stl', state: 'duplicate', fileId: null, existingFileId: '7', existingFileName: 'original.stl', kind: 'hash' },
    { uploadId: 'b', name: 'kaputt.stl', state: 'invalid', fileId: null, existingFileId: null, kind: 'invalid' },
    { uploadId: 'c', name: 'db.stl', state: 'invalid', fileId: null, existingFileId: null, kind: 'database' },
  ] }));
  const dialog = await screen.findByRole('dialog', { name: de.webImportResultTitle });
  expect(dialog).toHaveTextContent(de.impExistingModel.replace('{name}', 'original.stl'));
  expect(dialog.textContent).not.toContain('{');
  expect(dialog).toHaveTextContent(de.webUploadReasonUnreadable);
  expect(dialog).toHaveTextContent(de.webUploadReasonDatabase);
});
it('uses the singular for a single skipped file', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ jobId: 'job', state: 'completed', total: 2, done: 2, current: null, kind: null, files: [
    { uploadId: 'z', name: 'paket.zip', state: 'imported', fileId: null, existingFileId: null, kind: 'archive', models: 1, skipped: 1 },
    { uploadId: 'a', name: 'a.stl', state: 'imported', fileId: '1', existingFileId: null, kind: null },
  ] }));
  const dialog = await screen.findByRole('dialog', { name: de.webImportResultTitle });
  expect(dialog.querySelector('.import-counts')!.textContent).toContain('1 Datei übersprungen');
});

it('uses the singular in the archive summary line', async () => {
  await start(true);
  await act(async () => Events.latest.emit({ jobId: 'job', state: 'completed', total: 2, done: 2, current: null, kind: null, files: [
    { uploadId: 'z', name: 'paket.zip', state: 'imported', fileId: null, existingFileId: null, kind: 'archive', models: 1, skipped: 1 },
    { uploadId: 'a', name: 'a.stl', state: 'imported', fileId: '1', existingFileId: null, kind: null },
  ] }));
  expect(await screen.findByRole('dialog', { name: de.webImportResultTitle })).toHaveTextContent('1 Modell übernommen, 1 Datei übersprungen');
});

it('shows only the two latest completed jobs in the job list', async () => {
  await start(true);
  const done = (n: string) => ({ jobId: n, state: 'completed', total: 1, done: 1, current: null, kind: null, source: true, files: [] });
  await act(async () => { for (const n of ['j1', 'j2', 'j3']) Events.latest.emit(done(n)); });
  expect(screen.getAllByRole('button', { name: de.webUploadResults })).toHaveLength(2);
});
