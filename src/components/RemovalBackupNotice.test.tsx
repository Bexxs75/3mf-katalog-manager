import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { LanguageProviderWithDiagnostics as Provider } from '../test/renderWithDiagnostics';
import { RemovalBackupNotice } from './RemovalBackupNotice';
import { FolderTree as FolderTreeComponent } from './FolderTree';
import { useFolderExpansion } from '../hooks/useFolderExpansion';
import { dismissRemovalBackup, noteRemovalBackup } from '../lib/removalBackup';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { es } from '../i18n/es';
import { fr } from '../i18n/fr';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));

function FolderTree(props: Omit<Parameters<typeof FolderTreeComponent>[0], 'expansion'>) {
  return <FolderTreeComponent {...props} expansion={useFolderExpansion()} />;
}
const ARCHIVE = '/home/u/.local/share/app/update-backups/Katalog-Sicherung_2026-11-28_1400_vor-Entfernen.zip';
const folders = [{ id: '1', name: 'Parts', path: '/parts', parentId: null, count: 25 }];

beforeEach(() => vi.mocked(invoke).mockReset());
afterEach(() => act(() => dismissRemovalBackup()));

describe('notice about the backup taken before a large removal', () => {
  it('shows nothing until a removal reports a backup', () => {
    render(<Provider><RemovalBackupNotice /></Provider>);
    expect(screen.queryByRole('status')).toBeNull();
    // What the web and small removals answer carries no backup.
    act(() => { noteRemovalBackup(3); noteRemovalBackup(null); noteRemovalBackup({ removed: 3 }); noteRemovalBackup({ backupPath: '' }); });
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('says that a backup exists, where it is and where to restore it, until it is dismissed', () => {
    render(<Provider><RemovalBackupNotice /></Provider>);
    act(() => noteRemovalBackup({ removed: 25, backupPath: ARCHIVE }));
    const notice = screen.getByRole('status');
    expect(notice).toHaveTextContent('Vor dem Entfernen wurde der Katalog gesichert:');
    expect(notice).toHaveTextContent(ARCHIVE);
    expect(notice).toHaveTextContent('Einspielen unter Einstellungen → Wartung („Katalog aus Sicherung wiederherstellen …“).');
    fireEvent.click(screen.getByRole('button', { name: de.dateRenameNoticeDismiss }));
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('names the newest backup when a second removal follows', () => {
    render(<Provider><RemovalBackupNotice /></Provider>);
    act(() => noteRemovalBackup({ backupPath: ARCHIVE }));
    act(() => noteRemovalBackup({ modelCount: 30, folderCount: 1, backupPath: ARCHIVE.replace('.zip', '_2.zip') }));
    expect(screen.getAllByRole('status')).toHaveLength(1);
    expect(screen.getByRole('status')).toHaveTextContent('_vor-Entfernen_2.zip');
  });

  it('has its texts in every language and the restore hint names the maintenance entry', () => {
    for (const language of [de, en, es, fr]) {
      expect(language.removalBackupDone).not.toBe('');
      expect(language.removalBackupRestoreHint).toContain(language.settingsTabMaintenance);
      expect(language.removalBackupRestoreHint).toContain(language.importCatalogButton);
      expect(language.errRemovalBackupFailed).toContain('{0}');
    }
  });
});

describe('removing a folder from the catalog', () => {
  const openRemoval = async () => {
    fireEvent.contextMenu(screen.getByText('Parts'));
    // The loaded summary resets the confirmation tick in an effect.
    await act(async () => {
      fireEvent.click(screen.getByRole('menuitem', { name: 'Aus Katalog entfernen' }));
    });
    // From 20 models the removal dialog asks for a tick box (#100); the count sits in its own element.
    fireEvent.click(await screen.findByRole('checkbox', { name: /aus dem Katalog entfernen/ }));
    const button = screen.getByRole('button', { name: 'Aus Katalog entfernen' });
    await waitFor(() => expect(button).toBeEnabled());
    fireEvent.click(button);
  };

  it('shows where the backup is once the folder is removed', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ name: 'Parts', subfolderCount: 0, modelCount: 25 })
      .mockResolvedValueOnce({ modelCount: 25, folderCount: 1, backupPath: ARCHIVE });
    const onRemoved = vi.fn();
    render(<Provider><FolderTree folders={folders} totalModelCount={25} activeFolderId="all" onSelect={() => {}} onRemoved={onRemoved} /><RemovalBackupNotice /></Provider>);
    await openRemoval();
    await waitFor(() => expect(onRemoved).toHaveBeenCalledOnce());
    expect(screen.getByRole('status')).toHaveTextContent(ARCHIVE);
  });

  it('keeps the folder and explains it when the backup could not be written', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ name: 'Parts', subfolderCount: 0, modelCount: 25 })
      .mockRejectedValueOnce({ expected: true, message: 'removalBackupFailed', params: ['No space left on device (os error 28)'] });
    const onRemoved = vi.fn();
    render(<Provider><FolderTree folders={folders} totalModelCount={25} activeFolderId="all" onSelect={() => {}} onRemoved={onRemoved} /><RemovalBackupNotice /></Provider>);
    await openRemoval();
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Vor dem Entfernen konnte der Katalog nicht gesichert werden, deshalb wurde nichts entfernt. Grund: No space left on device (os error 28)');
    expect(onRemoved).not.toHaveBeenCalled();
    expect(screen.queryByRole('status')).toBeNull();
    expect(screen.getByRole('dialog')).toBeVisible();
  });
});
