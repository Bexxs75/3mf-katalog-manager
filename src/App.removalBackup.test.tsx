import { uiSettings } from './lib/uiSettings';
import { currentVersion as bundledVersion } from './lib/releaseNotes';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import App from './App';
import { LanguageProviderWithDiagnostics } from './test/renderWithDiagnostics';
import { UiDensityProvider } from './hooks/UiDensityContext';
import { dismissRemovalBackup } from './lib/removalBackup';
import { makeModelFile, makeModelFileSummary } from './test/factories';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), convertFileSrc: (path: string) => path }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock('@tauri-apps/api/webview', () => ({ getCurrentWebview: () => ({ onDragDropEvent: vi.fn().mockResolvedValue(() => {}) }) }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));
vi.mock('./components/BackgroundSnapshotRenderer', () => ({ BackgroundSnapshotRenderer: () => null }));
vi.mock('./components/ModelViewer', () => ({ ModelViewer: () => null }));

const ARCHIVE = '/data/update-backups/Katalog-Sicherung_2026-11-28_1400_vor-Entfernen.zip';
const model = makeModelFile({ id: '1', name: 'Cube.stl' });
let removed: boolean;
let removal: () => unknown;

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
    width: 800, height: 400, top: 0, left: 0, right: 800, bottom: 400, x: 0, y: 0, toJSON: () => ({}),
  });
  localStorage.clear();
  uiSettings.setItem('3mf-katalog-last-seen-version', bundledVersion);
  uiSettings.setItem('3mf-katalog-base-dir', '/old');
  uiSettings.setItem('3mf-katalog-setup-seen', '1');
  removed = false;
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd) => {
    if (cmd === 'get_app_version') return '0.19.1';
    if (cmd === 'has_step_preview' || cmd === 'is_preview_build' || cmd === 'get_printer_link_enabled') return false;
    if (cmd === 'register_existing_catalog_base_dir' || cmd === 'check_app_update' || cmd === 'get_last_printer_for_file') return null;
    if (cmd === 'list_file_summaries') return removed ? [] : [makeModelFileSummary(model)];
    if (cmd === 'list_files_by_ids') return removed ? [] : [model];
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'remove_files_from_catalog') return removal();
    return [];
  });
});
afterEach(() => act(() => dismissRemovalBackup()));

async function removeThroughContextMenu() {
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  fireEvent.contextMenu((await screen.findAllByText('Cube.stl'))[0]);
  fireEvent.click(screen.getByText('Aus Katalog entfernen'));
  await act(async () => { fireEvent.click(screen.getByText('Entfernen')); });
}

it('shows where the catalog was backed up after a removal that took a backup', async () => {
  removal = () => { removed = true; return { removed: 1, backupPath: ARCHIVE }; };
  await removeThroughContextMenu();
  await waitFor(() => expect(screen.queryAllByText('Cube.stl')).toHaveLength(0));
  const notice = (await screen.findByText('Vor dem Entfernen wurde der Katalog gesichert:')).closest('[role="status"]') as HTMLElement;
  expect(notice).toHaveTextContent(ARCHIVE);
  expect(notice).toHaveTextContent('Einspielen unter Einstellungen → Wartung');
});

it('shows no backup notice for a small removal', async () => {
  removal = () => { removed = true; return { removed: 1 }; };
  await removeThroughContextMenu();
  await waitFor(() => expect(screen.queryAllByText('Cube.stl')).toHaveLength(0));
  expect(screen.queryByText('Vor dem Entfernen wurde der Katalog gesichert:')).toBeNull();
});

it('keeps the models and explains why when the backup failed', async () => {
  removal = () => { throw { expected: true, message: 'removalBackupFailed', params: ['Permission denied (os error 13)'] }; };
  await removeThroughContextMenu();
  expect(await screen.findByText(/Vor dem Entfernen konnte der Katalog nicht gesichert werden, deshalb wurde nichts entfernt\. Grund: Permission denied \(os error 13\)/)).toBeVisible();
  expect(screen.queryAllByText('Cube.stl').length).toBeGreaterThan(0);
  expect(screen.queryByText('Vor dem Entfernen wurde der Katalog gesichert:')).toBeNull();
});
