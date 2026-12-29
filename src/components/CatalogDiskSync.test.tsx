import { Profiler } from 'react';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { ImportLockContext } from '../hooks/ImportLockContext';
import { CatalogDiskSync } from './CatalogDiskSync';
import { LanguageProvider } from '../i18n/LanguageContext';
import { diskSyncErrorCodes, type DiskScan } from '../lib/api/diskSync';

import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { es } from '../i18n/es';
import { fr } from '../i18n/fr';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
const drive = vi.hoisted(() => ({ slow: false }));
vi.mock('./StorageSlowNotice', () => ({ useStorageSlow: () => drive.slow }));
const empty: DiskScan = { newFiles: [], newFolders: [], renamedFiles: [], duplicateFiles: [], missingFiles: [], missingFolders: [], unreachableRoots: [], skippedPaths: [], trashBlockedCount: 0, knownCopyCount: 0 };
const changes: DiskScan = {
  ...empty,
  newFiles: [{ path: '/models/new.obj', relativePath: 'new.obj', root: '/models', id: null }],
  missingFiles: [{ path: '/models/gone.stl', relativePath: 'gone.stl', root: '/models', id: '42' }],
};
const renderSync = (onApplied = vi.fn().mockResolvedValue(undefined)) => {
  render(<LanguageProvider><CatalogDiskSync onApplied={onApplied} /></LanguageProvider>);
  return onApplied;
};
const removeBox = (dictionary: { diskSyncRemove: string } = de) => screen.getByRole('checkbox', { name: dictionary.diskSyncRemove });
beforeEach(() => { vi.resetAllMocks(); localStorage.clear(); drive.slow = false; });

describe('catalog disk sync', () => {
  it('keeps a click on the first commit before passive effects run', async () => {
    vi.mocked(invoke).mockResolvedValue(changes);
    let clicked = false;
    const clickFirst = () => {
      const box = document.querySelector<HTMLInputElement>('input[type="checkbox"]');
      if (box && !clicked) {
        clicked = true;
        box.click();
      }
    };
    render(<LanguageProvider><Profiler id="choices" onRender={clickFirst}><CatalogDiskSync onApplied={vi.fn()} /></Profiler></LanguageProvider>);
    await act(async () => {
      fireEvent.keyDown(document, { key: 'F5' });
    });
    expect(clicked).toBe(true);
    expect(screen.getAllByRole('checkbox')[0]).not.toBeChecked();
  });

  it.each([['de', 'Datei', 'Katalogordner'], ['en', 'File', 'Catalog folder'], ['es', 'Archivo', 'Carpeta del catálogo'], ['fr', 'Fichier', 'Dossier du catalogue']])('separates file and catalog folder in %s', async (language, fileLabel, rootLabel) => {
    localStorage.setItem('3mf-katalog-language', language);
    vi.mocked(invoke).mockResolvedValue(changes);
    renderSync();
    fireEvent.keyDown(document, { key: 'F5' });
    const dialog = await screen.findByRole('dialog');
    for (const item of within(dialog).getAllByRole('listitem')) {
      const fileRow = within(item).getByText(fileLabel).parentElement!;
      const rootRow = within(item).getByText(rootLabel).parentElement!;
      expect(fileRow).not.toBe(rootRow);
      expect(fileRow).toHaveTextContent(/new.obj|gone.stl/);
      expect(fileRow).not.toHaveTextContent('/models');
      expect(rootRow).toHaveTextContent('/models');
      expect(item).toHaveAttribute('title');
    }
  });
  it.each([['de', 'Ordner'], ['en', 'Folder'], ['es', 'Carpeta'], ['fr', 'Dossier']])('labels a new folder as folder, not file, in %s', async (language, folderLabel) => {
    localStorage.setItem('3mf-katalog-language', language);
    vi.mocked(invoke).mockResolvedValue({ ...empty, newFolders: [{ path: '/models/Neu', relativePath: 'Neu', root: '/models' }] });
    renderSync();
    fireEvent.keyDown(document, { key: 'F5' });
    const item = within(await screen.findByRole('dialog')).getByRole('listitem');
    expect(within(item).getByText(folderLabel).parentElement).toHaveTextContent('Neu');
    expect(within(item).queryByText({ de: 'Datei', en: 'File', es: 'Archivo', fr: 'Fichier' }[language]!)).toBeNull();
  });
  it.each([false, true])('stays open while applying unless the drive is slow (%s), and never applies twice', async slow => {
    let finish!: (value: unknown) => void;
    vi.mocked(invoke).mockResolvedValueOnce(changes).mockReturnValueOnce(new Promise(r => { finish = r; }));
    const onApplied = renderSync();
    fireEvent.keyDown(document, { key: 'F5' });
    const dialog = await screen.findByRole('dialog');
    drive.slow = slow;
    fireEvent.click(within(dialog).getByRole('button', { name: de.diskSyncApply }));
    expect(within(dialog).getByRole('button', { name: de.diskSyncRunning })).toBeDisabled();
    const later = within(dialog).getByRole('button', { name: de.diskSyncLater });
    if (!slow) expect(later).toBeDisabled();
    else {
      fireEvent.click(later);
      expect(screen.queryByRole('dialog')).toBeNull();
      fireEvent.keyDown(document, { key: 'F5' });
    }
    expect(invoke).toHaveBeenCalledTimes(2);
    await act(async () => finish({ fileIds: ['7'], folderIds: [], removedCount: 0, renamedCount: 0, notedCopyCount: 0, failedPaths: [] }));
    expect(onApplied).toHaveBeenCalledOnce();
  });
  it('runs via F5, prevents duplicate scans and reports unchanged catalogs', async () => {
    let resolve!: (scan: DiskScan) => void;
    vi.mocked(invoke).mockReturnValue(new Promise<DiskScan>(r => { resolve = r; }));
    renderSync();
    fireEvent.keyDown(document, { key: 'F5' });
    expect(screen.getByRole('button', { name: 'Gleiche ab…' })).toBeDisabled();
    fireEvent.keyDown(document, { key: 'F5' });
    expect(invoke).toHaveBeenCalledTimes(1);
    await act(async () => resolve(empty));
    expect(screen.getByRole('status')).toHaveTextContent('Alles aktuell');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByRole('button', { name: 'Mit Festplatte abgleichen' })).not.toBeDisabled();
    expect(screen.getByRole('button', { name: 'Mit Festplatte abgleichen' }).title).not.toContain('Noch nie');
  });
  it('exposes bidi controls in disk names while submitting their original paths', async () => {
    const path = '/models/foto\u202Egpj.stl';
    vi.mocked(invoke).mockResolvedValueOnce({ ...empty,
      newFiles: [{ path, relativePath: 'foto\u202Egpj.stl', root: '/models', id: null }],
    }).mockResolvedValueOnce({ fileIds: ['7'], folderIds: [], failedPaths: [], removedCount: 0 });
    renderSync();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: de.diskSyncRefresh })); });
    await screen.findByRole('dialog');
    expect(screen.getByText('foto[U+202E]gpj.stl').closest('li')).toHaveAttribute('title', '/models/foto[U+202E]gpj.stl');
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncApply }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('apply_catalog_disk_sync', {
      selection: { newPaths: [path], missingIds: [], removeMissing: false, renames: [] },
    }));
    await screen.findByRole('status');
  });
  it('defaults removal to OFF and Later never writes', async () => {
    vi.mocked(invoke).mockResolvedValue(changes);
    const reload = renderSync();
    fireEvent.click(screen.getByRole('button', { name: 'Mit Festplatte abgleichen' }));
    expect(await screen.findByRole('dialog')).toHaveAccessibleName('Abgleich mit der Festplatte');
    expect(removeBox()).not.toBeChecked();
    expect(screen.getByText('gone.stl')).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: 'Später' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(invoke).toHaveBeenCalledTimes(1); expect(reload).not.toHaveBeenCalled();
  });
  it.each([false, true])('only applies after confirmation with removeMissing=%s', async remove => {
    vi.mocked(invoke).mockResolvedValueOnce(changes).mockResolvedValueOnce({ fileIds: ['7'], folderIds: ['8'], failedPaths: [], removedCount: remove ? 1 : 0 });
    const reload = renderSync();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Mit Festplatte abgleichen' })); });
    await screen.findByRole('dialog');
    if (remove) fireEvent.click(removeBox());
    fireEvent.click(screen.getByRole('button', { name: 'Änderungen übernehmen' }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('apply_catalog_disk_sync', { selection: { newPaths: ['/models/new.obj'], missingIds: ['42'], removeMissing: remove, renames: [] } }));
    await waitFor(() => expect(reload).toHaveBeenCalledOnce());
    expect(await screen.findByRole('status')).toHaveTextContent('1 neue Datei');
  });
  it('hands the applied result (with the new file ids) to the caller', async () => {
    const applied = { fileIds: ['7'], folderIds: [], failedPaths: [], removedCount: 0 };
    vi.mocked(invoke).mockResolvedValueOnce(changes).mockResolvedValueOnce(applied);
    const onApplied = renderSync();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Mit Festplatte abgleichen' })); });
    await screen.findByRole('dialog');
    fireEvent.click(screen.getByRole('button', { name: 'Änderungen übernehmen' }));
    await waitFor(() => expect(onApplied).toHaveBeenCalledWith(expect.objectContaining({ fileIds: ['7'] })));
  });
  it('highlights new files with a constructed stylesheet, never a style element (strict CSP)', async () => {
    const rules: string[] = [];
    class FakeSheet { replaceSync(css: string) { rules.push(css); } }
    vi.stubGlobal('CSSStyleSheet', FakeSheet);
    Object.defineProperty(document, 'adoptedStyleSheets', { value: [], writable: true, configurable: true });
    let unmountView = () => {};
    try {
      const applied = { fileIds: ['7'], folderIds: ['f1'], failedPaths: [], removedCount: 0 };
      vi.mocked(invoke).mockResolvedValueOnce(changes).mockResolvedValueOnce(applied);
      const { unmount } = render(<LanguageProvider><CatalogDiskSync onApplied={vi.fn().mockResolvedValue(undefined)} /></LanguageProvider>);
      unmountView = unmount;
      await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Mit Festplatte abgleichen' })); });
      await screen.findByRole('dialog');
      fireEvent.click(screen.getByRole('button', { name: 'Änderungen übernehmen' }));
      await waitFor(() => expect(rules).toHaveLength(1));
      expect(rules[0]).toContain('[data-model-id="' + CSS.escape('7') + '"]');
      expect(rules[0]).toContain('[data-sync-folder-id="f1"]');
      expect(document.adoptedStyleSheets).toHaveLength(1);
      expect(document.querySelector('style')).toBeNull();
      unmountView();
      expect(document.adoptedStyleSheets).toHaveLength(0);
    } finally {
      unmountView();
      vi.unstubAllGlobals();
      Reflect.deleteProperty(document, 'adoptedStyleSheets');
    }
  });
  it('keeps the highlight until a click or key press, but at least 6 s and at most 120 s, and sets it before the refresh ends', async () => {
    const rules: string[] = [];
    class FakeSheet { replaceSync(css: string) { rules.push(css); } }
    vi.stubGlobal('CSSStyleSheet', FakeSheet);
    Object.defineProperty(document, 'adoptedStyleSheets', { value: [], writable: true, configurable: true });
    const sheets = () => document.adoptedStyleSheets.length;
    const applied = { fileIds: ['7'], folderIds: [], failedPaths: [], removedCount: 0 };
    const open = async (onApplied: () => Promise<unknown>) => {
      vi.mocked(invoke).mockResolvedValueOnce(changes).mockResolvedValueOnce(applied);
      const view = render(<LanguageProvider><CatalogDiskSync onApplied={onApplied} /></LanguageProvider>);
      await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Mit Festplatte abgleichen' })); });
      await screen.findByRole('dialog');
      vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] });
      fireEvent.click(screen.getByRole('button', { name: 'Änderungen übernehmen' }));
      await act(async () => { await vi.advanceTimersByTimeAsync(0); });
      return view;
    };
    try {
      // The refresh never finishes, yet the highlight is already there.
      let view = await open(() => new Promise(() => {}));
      expect(sheets()).toBe(1);
      await act(async () => { await vi.advanceTimersByTimeAsync(7000); });
      expect(sheets()).toBe(1); // no interaction: stays beyond 6 s
      fireEvent.mouseMove(document.body);
      expect(sheets()).toBe(1); // moving the mouse does not count
      fireEvent.pointerDown(document.body);
      expect(sheets()).toBe(0);
      view.unmount(); vi.useRealTimers();

      // An early key press waits for the 6 s minimum.
      view = await open(() => Promise.resolve());
      await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
      fireEvent.keyDown(document, { key: 'ArrowDown' });
      expect(sheets()).toBe(1);
      await act(async () => { await vi.advanceTimersByTimeAsync(5100); });
      expect(sheets()).toBe(0);
      view.unmount(); vi.useRealTimers();

      // Without any input it ends after 120 s.
      view = await open(() => Promise.resolve());
      await act(async () => { await vi.advanceTimersByTimeAsync(119000); });
      expect(sheets()).toBe(1);
      await act(async () => { await vi.advanceTimersByTimeAsync(1500); });
      expect(sheets()).toBe(0);
      view.unmount();
    } finally {
      vi.useRealTimers();
      vi.unstubAllGlobals();
      Reflect.deleteProperty(document, 'adoptedStyleSheets');
    }
  });
  it.each([['de', de], ['en', en], ['es', es], ['fr', fr]] as const)('the sync button holds both labels in one cell so its width does not change while running (%s)', (language, dictionary) => {
    localStorage.setItem('3mf-katalog-language', language);
    render(<LanguageProvider><CatalogDiskSync /></LanguageProvider>);
    const button = screen.getByRole('button', { name: dictionary.diskSyncRefresh });
    expect(button.className).toContain('whitespace-nowrap');
    const label = button.querySelector('[data-disk-sync-label]')!;
    expect(label.className).toContain('inline-grid');
    const [idle, running] = Array.from(label.children);
    expect(idle).toHaveTextContent(dictionary.diskSyncRefresh);
    expect(running).toHaveTextContent(dictionary.diskSyncRunning);
    expect(running.className).toContain('invisible');
    expect(running).toHaveAttribute('aria-hidden', 'true');
  });
  it('keeps the success toast when refreshing after apply fails', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(changes).mockResolvedValueOnce({ fileIds: ['7'], folderIds: [], failedPaths: [], removedCount: 0 });
    renderSync(vi.fn().mockRejectedValue(new Error('refresh failed')));
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: de.diskSyncRefresh })); });
    await screen.findByRole('dialog');
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncApply }));
    expect(await screen.findByRole('status')).toHaveTextContent('1 neue Datei');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });
  it('does not ask to check paths when the error has no paths', async () => {
    vi.mocked(invoke).mockRejectedValue({ code: 'diskSyncFailed', paths: [] });
    renderSync();
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncRefresh }));
    expect(await screen.findByRole('alert')).not.toHaveTextContent('angegebenen Pfade');
  });
  it.each(Object.entries({ de, en, es, fr }))('shows skipped folders even without changes in %s', async (language, dictionary) => {
    localStorage.setItem('3mf-katalog-language', language);
    vi.mocked(invoke).mockResolvedValue({ ...empty, skippedPaths: ['/models/private', '/models/restricted'] });
    renderSync();
    fireEvent.click(screen.getByRole('button', { name: dictionary.diskSyncRefresh }));
    expect(await screen.findByRole('dialog')).toHaveTextContent(dictionary.diskSyncSkipped.other.replace('{count}', '2'));
    expect(screen.getByText('/models/private')).toBeVisible();
    expect(screen.getByText('/models/restricted')).toBeVisible();
    expect(screen.queryByText(dictionary.diskSyncCurrent)).toBeNull();
    expect(screen.queryByRole('button', { name: dictionary.diskSyncApply })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: dictionary.diskSyncClose }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(invoke).toHaveBeenCalledTimes(1);
  });
  it('selects all or none per section without touching the other section or renames', async () => {
    const file = (n: string) => ({ path: `/models/${n}`, relativePath: n, root: '/models', id: null });
    vi.mocked(invoke).mockResolvedValue({
      ...empty,
      newFiles: [file('a.obj'), file('b.obj')],
      duplicateFiles: [{ ...file('c.obj'), duplicateOfName: 'x', duplicateOfPath: '/models/x.obj' }, { ...file('d.obj'), duplicateOfName: 'y', duplicateOfPath: '/models/y.obj' }],
      renamedFiles: [{ id: '7', oldPath: '/models/o.obj', oldRelativePath: 'o.obj', oldRoot: '/models', newPath: '/models/n.obj', newRelativePath: 'n.obj', root: '/models' }],
    });
    renderSync();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: de.diskSyncRefresh })); });
    await screen.findByRole('dialog');
    const box = (name: string) => screen.getByRole('checkbox', { name }) as HTMLInputElement;
    const checked = () => ['a.obj', 'b.obj', 'c.obj', 'd.obj', 'o.obj → n.obj'].map(n => box(n).checked);
    expect(checked()).toEqual([true, true, false, false, true]);
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncSelectNoneIn.replace('{section}', de.diskSyncNewHeading) }));
    expect(checked()).toEqual([false, false, false, false, true]);
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncSelectAllIn.replace('{section}', de.diskSyncDuplicateHeading) }));
    expect(checked()).toEqual([false, false, true, true, true]);
    // Single ticks keep working after a bulk action.
    fireEvent.click(box('c.obj'));
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncSelectAllIn.replace('{section}', de.diskSyncNewHeading) }));
    expect(checked()).toEqual([true, true, false, true, true]);
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncSelectNoneIn.replace('{section}', de.diskSyncDuplicateHeading) }));
    expect(checked()).toEqual([true, true, false, false, true]);
  });
  it.each(Object.entries({ de, en, es, fr }))('opens the dialog with a trash hint when that is the only finding in %s', async (language, dictionary) => {
    localStorage.setItem('3mf-katalog-language', language);
    vi.mocked(invoke).mockResolvedValue({ ...empty, trashBlockedCount: 3 });
    renderSync();
    fireEvent.click(screen.getByRole('button', { name: dictionary.diskSyncRefresh }));
    expect(await screen.findByRole('dialog')).toHaveTextContent(dictionary.diskSyncTrashBlocked.other.replace('{count}', '3'));
    expect(screen.queryByText(dictionary.diskSyncCurrent)).toBeNull();
    expect(screen.queryByRole('button', { name: dictionary.diskSyncApply })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: dictionary.diskSyncClose }));
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  it('shows the hint singular for one file and no hint for zero', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ ...empty, trashBlockedCount: 1 }).mockResolvedValueOnce({ ...changes });
    renderSync();
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncRefresh }));
    expect(await screen.findByRole('dialog')).toHaveTextContent(de.diskSyncTrashBlocked.one.replace('{count}', '1'));
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncClose }));
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: de.diskSyncRefresh })); });
    await screen.findByRole('dialog');
    expect(screen.getByRole('dialog')).not.toHaveTextContent('Papierkorb');
  });
  it('shows the missing-only action only while removal is checked', async () => {
    vi.mocked(invoke).mockResolvedValue({ ...empty, missingFiles: changes.missingFiles });
    renderSync();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: de.diskSyncRefresh })); });
    await screen.findByRole('dialog');
    expect(screen.queryByRole('button', { name: de.diskSyncRemoveAction })).toBeNull();
    expect(screen.getByRole('button', { name: de.diskSyncClose })).toBeVisible();
    fireEvent.click(removeBox());
    expect(screen.getByRole('button', { name: de.diskSyncRemoveAction })).toBeEnabled();
    fireEvent.click(removeBox());
    expect(screen.queryByRole('button', { name: de.diskSyncRemoveAction })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncClose }));
    expect(invoke).toHaveBeenCalledTimes(1);
  });
  it.each(Object.entries({ de, en, es, fr }))('removes missing files without importing anything in %s', async (language, dictionary) => {
    localStorage.setItem('3mf-katalog-language', language);
    vi.mocked(invoke).mockResolvedValueOnce({ ...empty, missingFiles: changes.missingFiles })
      .mockResolvedValueOnce({ fileIds: [], folderIds: [], failedPaths: [], removedCount: 1 });
    const reload = renderSync();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: dictionary.diskSyncRefresh })); });
    await screen.findByRole('dialog');
    expect(screen.queryByRole('button', { name: dictionary.diskSyncRemoveAction })).toBeNull();
    expect(invoke).toHaveBeenCalledTimes(1);
    fireEvent.click(removeBox(dictionary));
    const remove = screen.getByRole('button', { name: dictionary.diskSyncRemoveAction });
    expect(remove).toBeEnabled();
    fireEvent.click(remove);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('apply_catalog_disk_sync', {
      selection: { newPaths: [], missingIds: ['42'], removeMissing: true, renames: [] },
    }));
    await waitFor(() => expect(reload).toHaveBeenCalledOnce());
    expect(await screen.findByRole('status')).toHaveTextContent(dictionary.diskSyncRemoved.one.replace('{count}', '1'));
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  it.each(Object.entries({ de, en, es, fr }).flatMap(([language, dictionary]) =>
    [false, true].map(allFailed => ({ language, dictionary, allFailed }))))('reports unreadable files in $language (all failed: $allFailed)', async ({ language, dictionary, allFailed }) => {
    localStorage.setItem('3mf-katalog-language', language);
    vi.mocked(invoke).mockResolvedValueOnce(changes).mockResolvedValueOnce({
      fileIds: allFailed ? [] : ['7'], folderIds: [], removedCount: 0,
      failedPaths: [{ path: '/models/broken.3mf', reason: 'Invalid archive' }],
    });
    renderSync();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: dictionary.diskSyncRefresh })); });
    await screen.findByRole('dialog');
    fireEvent.click(screen.getByRole('button', { name: dictionary.diskSyncApply }));
    await waitFor(() => expect(screen.queryByRole('button', { name: dictionary.diskSyncApply })).toBeNull());
    // The toast is set a microtask after the dialog's apply button disappears, so wait for it.
    // Looked up again each time: with every file failing the result is a dialog, and one is there before the result.
    const role = allFailed ? 'dialog' : 'status';
    await waitFor(() => expect(screen.getByRole(role)).toHaveTextContent(dictionary.diskSyncUnreadable.one.replace('{count}', '1')));
    const result = screen.getByRole(role);
    expect(result).toHaveTextContent('/models/broken.3mf');
    if (allFailed) {
      expect(screen.queryByRole('status')).toBeNull();
      fireEvent.click(screen.getByRole('button', { name: dictionary.diskSyncClose }));
      expect(screen.queryByRole('dialog')).toBeNull();
    } else expect(screen.queryByRole('dialog')).toBeNull();
  });
  // Issue #99: a catalog folder that is gone or not connected no longer blocks the rest.
  const unavailable = (kind: 'deleted' | 'unreachable' | 'empty', modelCount = 3, over: Partial<DiskScan> = {}): DiskScan =>
    ({ ...empty, unreachableRoots: ['/models/Eingang'], unavailableRoots: [{ path: '/models/Eingang', kind, modelCount }], ...over });
  const appliedResult = (over = {}) => ({ fileIds: [], folderIds: [], renamedIds: [], renamedCount: 0, removedCount: 0, failedPaths: [], notedCopyCount: 0, knownCopyCount: 0, removedRoots: [], skippedRoots: [], ...over });
  const openDialog = async () => {
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Mit Festplatte abgleichen' })); });
    return screen.findByRole('dialog');
  };
  it('names an unavailable folder, still offers the other findings, and skipping removes nothing', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(unavailable('deleted', 3, { newFiles: changes.newFiles }))
      .mockResolvedValueOnce(appliedResult({ fileIds: ['7'], skippedRoots: ['/models/Eingang'] }));
    renderSync();
    const dialog = await openDialog();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(within(dialog).getByText(de.diskSyncUnavailableHeading)).toBeTruthy();
    expect(within(dialog).getByText(de.diskSyncUnavailableCount.one.replace('{count}', '1'))).toBeTruthy();
    const group = within(dialog).getByRole('group', { name: '/models/Eingang' });
    expect(group).toHaveAccessibleDescription(de.diskSyncUnavailableDeleted);
    expect(within(group).getByRole('radio', { name: de.diskSyncRootSkip })).toBeChecked();
    expect(within(dialog).getByRole('checkbox', { name: 'new.obj' })).toBeChecked();
    fireEvent.click(within(dialog).getByRole('button', { name: de.diskSyncApply }));
    await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('apply_catalog_disk_sync', { selection: { newPaths: ['/models/new.obj'], missingIds: [], removeMissing: false, renames: [] } }));
    const toast = await screen.findByRole('status');
    expect(toast).toHaveTextContent(de.diskSyncSkippedRoots);
    expect(toast).toHaveTextContent('/models/Eingang');
  });
  it('removes a deleted folder from the catalog with a plain choice', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(unavailable('deleted')).mockResolvedValueOnce(appliedResult({ removedCount: 3, removedRoots: ['/models/Eingang'] }));
    renderSync();
    const dialog = await openDialog();
    expect(within(dialog).queryByRole('button', { name: de.diskSyncRemoveAction })).toBeNull();
    fireEvent.click(within(dialog).getByRole('radio', { name: de.diskSyncRootRemove.other.replace('{count}', '3') }));
    expect(within(dialog).queryByRole('checkbox')).toBeNull();
    fireEvent.click(within(dialog).getByRole('button', { name: de.diskSyncRemoveAction }));
    await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('apply_catalog_disk_sync', { selection: { newPaths: [], missingIds: [], removeMissing: false, renames: [], removeRoots: [{ path: '/models/Eingang' }] } }));
    expect(await screen.findByRole('status')).toHaveTextContent(de.diskSyncRemoved.other.replace('{count}', '3'));
  });
  it.each(['unreachable', 'empty'] as const)('a %s folder is only removed after the extra confirmation naming the model count', async kind => {
    vi.mocked(invoke).mockResolvedValueOnce(unavailable(kind, 5)).mockResolvedValueOnce(appliedResult({ removedCount: 5, removedRoots: ['/models/Eingang'] }));
    renderSync();
    const dialog = await openDialog();
    const group = within(dialog).getByRole('group', { name: '/models/Eingang' });
    expect(group).toHaveAccessibleDescription(kind === 'empty' ? de.diskSyncUnavailableEmpty : de.diskSyncUnavailableUnreachable);
    expect(within(group).queryByRole('radio', { name: de.diskSyncRootRemove.other.replace('{count}', '5') })).toBeNull();
    fireEvent.click(within(group).getByRole('radio', { name: de.diskSyncRootRemoveAnyway }));
    expect(within(dialog).queryByRole('button', { name: de.diskSyncRemoveAction })).toBeNull();
    const confirm = within(group).getByRole('checkbox', { name: de.diskSyncRootConfirm.other.replace('{count}', '5') });
    fireEvent.click(confirm);
    fireEvent.click(within(dialog).getByRole('button', { name: de.diskSyncRemoveAction }));
    await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('apply_catalog_disk_sync', { selection: { newPaths: [], missingIds: [], removeMissing: false, renames: [], removeRoots: [{ path: '/models/Eingang', confirmedModels: 5 }] } }));
  });
  it('going back to skip drops the removal and the confirmation', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(unavailable('unreachable', 5));
    renderSync();
    const dialog = await openDialog();
    fireEvent.click(within(dialog).getByRole('radio', { name: de.diskSyncRootRemoveAnyway }));
    fireEvent.click(within(dialog).getByRole('checkbox', { name: de.diskSyncRootConfirm.other.replace('{count}', '5') }));
    fireEvent.click(within(dialog).getByRole('radio', { name: de.diskSyncRootSkip }));
    expect(within(dialog).queryByRole('checkbox')).toBeNull();
    expect(within(dialog).queryByRole('button', { name: de.diskSyncRemoveAction })).toBeNull();
    fireEvent.click(within(dialog).getByRole('button', { name: de.diskSyncClose }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(vi.mocked(invoke).mock.calls.every(([command]) => command === 'scan_catalog_disk')).toBe(true);
  });
  it.each(Object.entries({ de, en, es, fr }))('has the texts for unavailable folders in %s', (_, dictionary) => {
    for (const key of ['diskSyncUnavailableCount', 'diskSyncRootRemove', 'diskSyncRootConfirm'] as const) {
      expect(dictionary[key].one).toContain('{count}');
      expect(dictionary[key].other).toContain('{count}');
    }
    for (const key of ['diskSyncUnavailableHeading', 'diskSyncUnavailableDeleted', 'diskSyncUnavailableUnreachable', 'diskSyncUnavailableEmpty', 'diskSyncRootSkip', 'diskSyncRootRemoveAnyway', 'diskSyncRootRemoveHint', 'diskSyncSkippedRoots'] as const) {
      expect(dictionary[key].length).toBeGreaterThan(3);
    }
  });
  it('shows backend errors and Escape restores focus without applying', async () => {
    vi.mocked(invoke).mockRejectedValue({ code: 'diskSyncFailed', paths: [] });
    renderSync();
    const button = screen.getByRole('button', { name: 'Mit Festplatte abgleichen' }); button.focus();
    fireEvent.click(button);
    expect(await screen.findByRole('alert')).toHaveTextContent('Der Abgleich ist fehlgeschlagen.');
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull(); expect(button).toHaveFocus();
    expect(invoke).toHaveBeenCalledTimes(1);
  });
  it.each(Object.entries({ de, en, es, fr }).flatMap(([language, dictionary]) =>
    diskSyncErrorCodes.map(code => ({ language, dictionary, code }))))('translates $code in $language on apply', async ({ language, dictionary, code }) => {
    localStorage.setItem('3mf-katalog-language', language);
    vi.mocked(invoke).mockResolvedValueOnce(changes).mockRejectedValueOnce({ code, paths: ['/models/problem.obj'] });
    renderSync();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: dictionary.diskSyncRefresh })); });
    await screen.findByRole('dialog');
    fireEvent.click(screen.getByRole('button', { name: dictionary.diskSyncApply }));
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(dictionary[code]);
    expect(screen.getByRole('listitem')).toHaveTextContent('/models/problem.obj');
    expect(alert).not.toHaveTextContent(code);
  });
  it('translates scan errors and hides untranslated internal errors', async () => {
    vi.mocked(invoke).mockRejectedValueOnce({ code: 'diskSyncStale', paths: [] }).mockRejectedValueOnce({ message: 'Interner deutscher Fehler', expected: false });
    renderSync();
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncRefresh }));
    expect(await screen.findByRole('alert')).toHaveTextContent(de.diskSyncStale);
    fireEvent.click(screen.getByRole('button', { name: de.diskSyncRetry }));
    await waitFor(() => expect(screen.getByRole('alert')).toHaveTextContent(de.diskSyncFailed));
    expect(screen.getByRole('alert')).not.toHaveTextContent('Interner deutscher Fehler');
  });
  it('traps keyboard focus in the result dialog', async () => {
    vi.mocked(invoke).mockResolvedValue(changes); renderSync();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Mit Festplatte abgleichen' })); });
    await screen.findByRole('dialog');
    const apply = screen.getByRole('button', { name: 'Änderungen übernehmen' }); apply.focus();
    fireEvent.keyDown(document, { key: 'Tab' }); expect(screen.getByRole('button', { name: de.diskSyncSelectAllIn.replace('{section}', de.diskSyncNewHeading) })).toHaveFocus();
    fireEvent.keyDown(document, { key: 'Tab', shiftKey: true }); expect(apply).toHaveFocus();
  });
  it('does not scan during an import or outside the catalog area', () => {
    const { rerender } = render(<LanguageProvider><ImportLockContext.Provider value={true}><CatalogDiskSync /></ImportLockContext.Provider></LanguageProvider>);
    expect(screen.getByRole('button', { name: 'Mit Festplatte abgleichen' })).toBeDisabled();
    fireEvent.keyDown(document, { key: 'F5' });
    expect(invoke).not.toHaveBeenCalled();
    rerender(<LanguageProvider><CatalogDiskSync active={false} /></LanguageProvider>);
    expect(screen.queryByRole('button', { name: 'Mit Festplatte abgleichen' })).toBeNull();
    fireEvent.keyDown(document, { key: 'F5' });
    expect(invoke).not.toHaveBeenCalled();
  });
  describe('renamed files and copies of existing models', () => {
    const grouped: DiskScan = {
      ...empty,
      renamedFiles: [
        { id: '1', oldPath: '/models/Drucker-Teile/Halter.3mf', oldRelativePath: 'Drucker-Teile/Halter.3mf', oldRoot: '/models', newPath: '/models/Druckerteile/Halter.3mf', newRelativePath: 'Druckerteile/Halter.3mf', root: '/models' },
        { id: '2', oldPath: '/models/Deko/Vase.stl', oldRelativePath: 'Deko/Vase.stl', oldRoot: '/models', newPath: '/models/Deko/Vase_v2.stl', newRelativePath: 'Deko/Vase_v2.stl', root: '/models' },
      ],
      newFiles: [{ path: '/models/Deko/Schale.3mf', relativePath: 'Deko/Schale.3mf', root: '/models', id: null }],
      duplicateFiles: [{ path: '/models/Deko/Vase - Kopie.3mf', relativePath: 'Deko/Vase - Kopie.3mf', root: '/models', id: null, duplicateOfName: 'Vase.3mf', duplicateOfPath: '/models/Deko/Vase.3mf' }],
    };
    const open = async (scan: DiskScan = grouped) => {
      vi.mocked(invoke).mockResolvedValueOnce(scan);
      const reload = renderSync();
      await act(async () => { fireEvent.click(screen.getByRole('button', { name: de.diskSyncRefresh })); });
      const dialog = await screen.findByRole('dialog');
      return { reload, dialog };
    };
    const box = (name: string) => screen.getByRole('checkbox', { name });
    const applied = { fileIds: [], folderIds: [], renamedIds: ['1', '2'], renamedCount: 2, removedCount: 0, failedPaths: [] };

    it('shows the groups, the old and new path and the copy hint', async () => {
      const { dialog } = await open();
      for (const heading of [de.diskSyncRenamedHeading, de.diskSyncNewHeading, de.diskSyncDuplicateHeading]) expect(within(dialog).getByRole('heading', { name: new RegExp(heading) })).toBeVisible();
      expect(dialog).toHaveTextContent('2 umbenannt/verschoben');
      expect(dialog).toHaveTextContent('1 mit gleichem Inhalt');
      const halter = box('Drucker-Teile/Halter.3mf → Druckerteile/Halter.3mf').closest('li')!;
      expect(halter.querySelector('s')).toHaveTextContent('Drucker-Teile/Halter.3mf');
      expect(halter).toHaveTextContent('Druckerteile/Halter.3mf');
      expect(halter).toHaveTextContent('Ordner „Drucker-Teile“ → „Druckerteile“ · Tags und Favorit bleiben erhalten');
      expect(box('Deko/Vase.stl → Deko/Vase_v2.stl').closest('li')).toHaveTextContent('Datei umbenannt · Tags und Favorit bleiben erhalten');
      expect(box('Deko/Vase - Kopie.3mf').closest('li')).toHaveTextContent('Gleicher Inhalt wie „/models/Deko/Vase.3mf“ (schon im Katalog)');
      expect(dialog).toHaveTextContent(de.diskSyncRenamedHint);
      expect(dialog).toHaveTextContent(de.diskSyncDuplicateHint);
    });
    it('preselects renamed and new files but not copies', async () => {
      await open();
      expect(box('Drucker-Teile/Halter.3mf → Druckerteile/Halter.3mf')).toBeChecked();
      expect(box('Deko/Vase.stl → Deko/Vase_v2.stl')).toBeChecked();
      expect(box('Deko/Schale.3mf')).toBeChecked();
      expect(box('Deko/Vase - Kopie.3mf')).not.toBeChecked();
    });
    it('sends only what is ticked', async () => {
      const { reload } = await open();
      vi.mocked(invoke).mockResolvedValueOnce(applied);
      fireEvent.click(box('Deko/Vase.stl → Deko/Vase_v2.stl'));
      fireEvent.click(box('Deko/Schale.3mf'));
      fireEvent.click(box('Deko/Vase - Kopie.3mf'));
      fireEvent.click(screen.getByRole('button', { name: de.diskSyncApply }));
      await waitFor(() => expect(invoke).toHaveBeenCalledWith('apply_catalog_disk_sync', { selection: {
        newPaths: ['/models/Deko/Vase - Kopie.3mf'], missingIds: [], removeMissing: false,
        renames: [{ id: '1', newPath: '/models/Druckerteile/Halter.3mf' }],
      } }));
      await waitFor(() => expect(reload).toHaveBeenCalledOnce());
      expect(await screen.findByRole('status')).toHaveTextContent('2 umbenannt/verschoben');
    });
    it('sends the preselection unchanged when nothing is touched', async () => {
      await open();
      vi.mocked(invoke).mockResolvedValueOnce(applied);
      fireEvent.click(screen.getByRole('button', { name: de.diskSyncApply }));
      await waitFor(() => expect(invoke).toHaveBeenCalledWith('apply_catalog_disk_sync', { selection: {
        newPaths: ['/models/Deko/Schale.3mf'], missingIds: [], removeMissing: false,
        renames: [{ id: '1', newPath: '/models/Druckerteile/Halter.3mf' }, { id: '2', newPath: '/models/Deko/Vase_v2.stl' }],
        declinedCopies: ['/models/Deko/Vase - Kopie.3mf'],
      } }));
    });
    it('says that copies left unticked are remembered', async () => {
      const { dialog } = await open();
      expect(dialog).toHaveTextContent(de.kcDialogHint);
      expect(de.kcDialogHint).toBe('Nicht gewählte Kopien werden gemerkt und beim nächsten Abgleich nicht mehr angeboten.');
    });
    it('sends copies left unticked as declinedCopies and names how many were remembered', async () => {
      await open();
      vi.mocked(invoke).mockResolvedValueOnce({ ...applied, notedCopyCount: 1, knownCopyCount: 4 });
      fireEvent.click(screen.getByRole('button', { name: de.diskSyncApply }));
      await waitFor(() => expect(vi.mocked(invoke).mock.calls[vi.mocked(invoke).mock.calls.length - 1][1]).toMatchObject({ selection: { declinedCopies: ['/models/Deko/Vase - Kopie.3mf'] } }));
      expect(await screen.findByRole('status')).toHaveTextContent('1 Kopie gemerkt');
    });
    it('does not send a ticked copy as declined and does not mention remembering when none was', async () => {
      await open();
      vi.mocked(invoke).mockResolvedValueOnce({ ...applied, notedCopyCount: 0, knownCopyCount: 0 });
      fireEvent.click(box('Deko/Vase - Kopie.3mf'));
      fireEvent.click(screen.getByRole('button', { name: de.diskSyncApply }));
      await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('apply_catalog_disk_sync', { selection: expect.not.objectContaining({ declinedCopies: expect.anything() }) }));
      expect(await screen.findByRole('status')).not.toHaveTextContent('gemerkt');
    });
    it('can be applied with nothing ticked when only copies are listed, which remembers them', async () => {
      await open({ ...empty, duplicateFiles: grouped.duplicateFiles });
      vi.mocked(invoke).mockResolvedValueOnce({ ...applied, renamedIds: [], renamedCount: 0, notedCopyCount: 1, knownCopyCount: 1 });
      const apply = screen.getByRole('button', { name: de.diskSyncApply });
      expect(apply).toBeEnabled();
      fireEvent.click(apply);
      await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('apply_catalog_disk_sync', { selection: {
        newPaths: [], missingIds: [], removeMissing: false, renames: [], declinedCopies: ['/models/Deko/Vase - Kopie.3mf'],
      } }));
    });
    it('can be operated with the keyboard and keeps focus on the checkbox', async () => {
      await open();
      const copy = box('Deko/Vase - Kopie.3mf');
      expect(copy.tagName).toBe('INPUT'); expect(copy).toHaveAttribute('type', 'checkbox');
      copy.focus();
      // Space on a focused checkbox is a click.
      fireEvent.click(copy);
      expect(copy).toBeChecked(); expect(copy).toHaveFocus();
      fireEvent.click(copy);
      expect(copy).not.toBeChecked(); expect(copy).toHaveFocus();
    });
    it('disables the apply button when everything is unticked and no copy is listed', async () => {
      await open({ ...grouped, duplicateFiles: [] });
      for (const name of ['Drucker-Teile/Halter.3mf → Druckerteile/Halter.3mf', 'Deko/Vase.stl → Deko/Vase_v2.stl', 'Deko/Schale.3mf']) fireEvent.click(box(name));
      await waitFor(() => expect(screen.getByRole('button', { name: de.diskSyncApply })).toBeDisabled());
    });
    it('keeps the apply button enabled while copies are listed, because applying remembers the unticked ones', async () => {
      await open();
      for (const name of ['Drucker-Teile/Halter.3mf → Druckerteile/Halter.3mf', 'Deko/Vase.stl → Deko/Vase_v2.stl', 'Deko/Schale.3mf']) fireEvent.click(box(name));
      await waitFor(() => expect(box('Deko/Schale.3mf')).not.toBeChecked());
      expect(screen.getByRole('button', { name: de.diskSyncApply })).toBeEnabled();
    });
    it('offers a scan that only contains renames', async () => {
      await open({ ...empty, renamedFiles: grouped.renamedFiles });
      expect(screen.queryByRole('heading', { name: de.diskSyncNewHeading })).toBeNull();
      expect(screen.getByRole('button', { name: de.diskSyncApply })).toBeEnabled();
    });
    it.each(Object.entries({ de, en, es, fr }))('has the texts for the new groups in %s', (_language, dictionary) => {
      const keys = ['diskSyncRenamedHeading', 'diskSyncDuplicateHeading', 'diskSyncPreselected', 'diskSyncNotPreselected', 'diskSyncRenamedHint', 'diskSyncDuplicateHint', 'diskSyncDuplicateOf', 'diskSyncRenamedFolderSub', 'diskSyncRenamedFileSub', 'diskSyncKeepsData', 'diskSyncTopLevel'] as const;
      for (const key of keys) expect(dictionary[key].trim()).not.toBe('');
      expect(dictionary.diskSyncDuplicateOf).toContain('{name}');
      expect(dictionary.diskSyncRenamedFolderSub).toContain('{from}');
      expect(dictionary.diskSyncRenamedFolderSub).toContain('{to}');
      for (const key of ['diskSyncRenamed', 'diskSyncDuplicates'] as const) { expect(dictionary[key].one).toContain('{count}'); expect(dictionary[key].other).toContain('{count}'); }
    });
  });

});

describe('request from outside (start notice)', () => {
  it('opens the same scan and dialog as the button, once, and not under another dialog', async () => {
    const { requestDiskSync } = await import('../lib/api/diskSync');
    vi.mocked(invoke).mockResolvedValue(changes);
    renderSync();
    act(() => requestDiskSync());
    expect(await screen.findByRole('dialog')).toBeTruthy();
    expect(invoke).toHaveBeenCalledWith('scan_catalog_disk');
    act(() => requestDiskSync());
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'scan_catalog_disk')).toHaveLength(1);
  });
  it('stops listening when the component is gone', async () => {
    const { requestDiskSync } = await import('../lib/api/diskSync');
    vi.mocked(invoke).mockResolvedValue(changes);
    const view = render(<LanguageProvider><CatalogDiskSync /></LanguageProvider>);
    view.unmount();
    act(() => requestDiskSync());
    expect(invoke).not.toHaveBeenCalled();
  });
});
