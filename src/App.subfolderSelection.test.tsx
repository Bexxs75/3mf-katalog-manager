import { uiSettings } from './lib/uiSettings';
import { currentVersion as bundledVersion } from './lib/releaseNotes';
import { beforeEach, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import App from './App';
import { LanguageProviderWithDiagnostics } from './test/renderWithDiagnostics';
import { UiDensityProvider } from './hooks/UiDensityContext';
import { de } from './i18n/de';
import { makeFolder, makeModelFile, makeModelFileSummary } from './test/factories';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), convertFileSrc: (path: string) => path }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock('@tauri-apps/api/webview', () => ({ getCurrentWebview: () => ({ onDragDropEvent: vi.fn().mockResolvedValue(() => {}) }) }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));
vi.mock('./components/BackgroundSnapshotRenderer', () => ({ BackgroundSnapshotRenderer: () => null }));
vi.mock('./components/ModelViewer', () => ({ ModelViewer: () => null }));

const folders = [makeFolder({ id: 'parent', name: 'Parent' }), makeFolder({ id: 'child', name: 'Child', parentId: 'parent' })];
const direct = makeModelFile({ id: '1', name: 'Direct.stl', folderId: 'parent' });
const nested = makeModelFile({ id: '2', name: 'Nested.stl', folderId: 'child' });
const deleted: string[][] = [];

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
    width: 800, height: 400, top: 0, left: 0, right: 800, bottom: 400, x: 0, y: 0, toJSON: () => ({}),
  });
  localStorage.clear();
  localStorage.setItem('3mf-katalog-last-seen-version', bundledVersion);
  localStorage.setItem('3mf-katalog-base-dir', '/old');
  localStorage.setItem('3mf-katalog-setup-seen', '1');
  deleted.length = 0;
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === 'get_app_version') return '0.15.0';
    if (cmd === 'has_step_preview' || cmd === 'is_preview_build' || cmd === 'get_printer_link_enabled') return false;
    if (cmd === 'register_existing_catalog_base_dir' || cmd === 'check_app_update' || cmd === 'get_last_printer_for_file') return null;
    if (cmd === 'list_folders') return folders;
    if (cmd === 'list_file_summaries') return [direct, nested].map(makeModelFileSummary);
    if (cmd === 'list_files_by_ids') return [direct, nested];
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'delete_files') { deleted.push((args as { ids: string[] }).ids); return null; }
    return [];
  });
});

async function openParent() {
  await act(async () => { render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>); });
  const sidebar = within(screen.getByRole('separator').closest('aside')!);
  fireEvent.click(sidebar.getByText('Parent'));
  await screen.findAllByText('Direct.stl');
}

// Selects the model of the subfolder, then the switch is turned off the given way.
it.each([
  ['in the header', () => fireEvent.click(screen.getByRole('switch', { name: de.subfoldersToggle }))],
  ['in the other window', () => act(() => uiSettings.setItem('3mf-katalog-include-subfolders', 'false'))],
])('drops a subfolder model from the selection when the subfolder switch is turned off %s', async (_label, turnOff) => {
  await openParent();
  // Sorted by name: Direct first, Nested second.
  fireEvent.click(screen.getAllByRole('checkbox')[1]);
  expect(screen.getByText('1 ausgewählt')).toBeTruthy();
  turnOff();
  await waitFor(() => expect(screen.queryAllByText('Nested.stl')).toHaveLength(0));
  expect(screen.getByText('0 ausgewählt')).toBeTruthy();
  expect(deleted).toEqual([]);
});

it('keeps all subfolder sections in the Folder and List views while the switch is off and hides the switch there', async () => {
  uiSettings.setItem('3mf-katalog-include-subfolders', 'false');
  await openParent();
  expect(screen.queryAllByText('Nested.stl')).toHaveLength(0);
  expect(screen.getByRole('switch', { name: de.subfoldersToggle })).toBeTruthy();
  for (const view of [de.viewFolder, de.viewList]) {
    fireEvent.click(within(screen.getByRole('banner')).getByRole('button', { name: view }));
    expect((await screen.findAllByText('Nested.stl')).length).toBeGreaterThan(0);
    expect(screen.getAllByText('Child').length).toBeGreaterThan(0);
    expect(screen.queryByRole('switch', { name: de.subfoldersToggle })).toBeNull();
  }
});
