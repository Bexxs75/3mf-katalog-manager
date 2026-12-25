import { login, authenticationFailed } from './lib/webSession';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
import App from './App';
import * as transport from './lib/transport';
import { WEB_READ_COMMANDS, WEB_WRITE_COMMANDS } from './lib/readOnly';
import { de } from './i18n/de';
import { chooseSelect } from './test/select';
import { RuntimeEnvironmentProvider } from './hooks/useRuntimeEnvironment';
import { LanguageProviderWithDiagnostics } from './test/renderWithDiagnostics';
import { UiDensityProvider } from './hooks/UiDensityContext';
import { makeFolder, makeModelFile, makeModelFileSummary } from './test/factories';

vi.mock('three', async importOriginal => ({
  ...await importOriginal<typeof import('three')>(),
  WebGLRenderer: function () {
    return { domElement: document.createElement('canvas'), setPixelRatio() {}, setSize() {}, render() {}, forceContextLoss() {}, dispose() {} };
  },
}));

let failing: string[] = [];
let folderOf: Record<string, string>;
let commands: { command: string; args: unknown }[];
const spyInvoke = () => vi.spyOn(transport, 'invoke');
let attempted: ReturnType<typeof spyInvoke>;
const models = [
  makeModelFile({ id: '1', name: 'Alpha.stl', folderId: 'root' }),
  makeModelFile({ id: '2', name: 'Beta.stl', folderId: 'root' }),
  makeModelFile({ id: '3', name: 'Gamma.stl', folderId: 'root' }),
  makeModelFile({ id: '4', name: 'Delta.stl', folderId: 'root' }),
  makeModelFile({ id: '5', name: 'Epsilon.stl', folderId: 'root' }),
];
const lighthouse = {
  id: 'b2', name: 'Lighthouse', kind: 'parts', createdAt: '2026-11-02T00:00:00Z',
  members: [{ fileId: '4', position: 0, label: null, inTrash: false }, { fileId: '5', position: 1, label: null, inTrash: false }],
};
const harbour = {
  id: 'b1', name: 'Harbour', kind: 'variants', createdAt: '2026-11-01T00:00:00Z',
  members: [{ fileId: '1', position: 0, label: 'big', inTrash: false }, { fileId: '2', position: 1, label: null, inTrash: false }],
};

beforeEach(() => {
  vi.stubEnv('VITE_TARGET', 'web'); localStorage.clear();
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({ width: 800, height: 400, top: 0, left: 0, right: 800, bottom: 400, x: 0, y: 0, toJSON: () => ({}) });
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(400);
  attempted = vi.spyOn(transport, 'invoke'); commands = []; folderOf = {}; failing = [];
  vi.stubGlobal('fetch', vi.fn(async (url: string, options?: RequestInit) => {
    if (url === '/api/login') return Response.json({ authenticated: true, writable: true, fileOps: true, csrfToken: 'test', mustChangePassword: false });
    const command = url.split('/').slice(-1)[0];
    const args = JSON.parse(String(options?.body ?? '{}'));
    commands.push({ command, args });
    const value = command === 'list_file_summaries' ? models.map(m => makeModelFileSummary({ ...m, folderId: folderOf[m.id] ?? m.folderId }))
      : command === 'list_files_by_ids' ? (args.ids.length === 1 ? [] : models.filter(m => args.ids.includes(m.id)))
      : command === 'move_files_to_folder' ? (args.fileIds as string[]).map(id => {
        const ok = !failing.includes(id);
        if (ok) folderOf[id] = args.folderId;
        return ok ? { id, ok: true } : { id, ok: false, kind: 'generic' };
      })
      : command === 'list_bundles' ? [harbour, lighthouse]
      : command === 'list_collections' ? [{ id: 'c1', name: 'Garten', modelCount: 0 }]
      : command === 'list_folders' ? [makeFolder({ id: 'root', name: 'Web folder' }), makeFolder({ id: 'dest', name: 'Target folder' })]
      : command === 'empty_trash_summary' ? { count: 0, bytes: 0 }
      : command === 'get_app_version' ? '0.1.0' : ['has_step_preview', 'is_preview_build'].includes(command) ? false : command === 'list_all_file_tags' ? {} : [];
    return Response.json(value);
  }));
});
afterEach(() => {
  cleanup(); authenticationFailed(401);
  // The transport guard must not mask a UI regression: every command the bundle views use is known to the web server.
  const known = [...WEB_READ_COMMANDS, ...WEB_WRITE_COMMANDS] as readonly string[];
  expect(attempted.mock.calls.map(([command]) => command).filter(command => !known.includes(command))).toEqual([]);
  expect(commands.map(entry => entry.command).filter(command => !known.includes(command))).toEqual([]);
  vi.restoreAllMocks(); vi.unstubAllGlobals(); vi.unstubAllEnvs();
});

async function start(signedIn: boolean) {
  if (signedIn) await login('password');
  localStorage.setItem('3mf-katalog-density', 'compact');
  localStorage.setItem('3mf-katalog-base-dir', '/old');
  await act(async () => { render(<RuntimeEnvironmentProvider><LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics></RuntimeEnvironmentProvider>); });
  await screen.findAllByText('Gamma.stl');
}
const click = async (element: HTMLElement) => { await act(async () => { fireEvent.click(element); }); };
const card = (id = 'b1') => document.querySelector(`[data-bundle-id="${id}"]`) as HTMLElement;
const called = (name: string) => commands.filter(entry => entry.command === name).map(entry => entry.args);



async function moveInto(dialog: HTMLElement) {
  chooseSelect(within(dialog).getByRole('combobox'), 'dest');
  await click(within(dialog).getByRole('button', { name: de.moveDialogConfirm }));
}
const mark = async (id: string) => click(within(card(id)).getByRole('checkbox'));

it('moves two marked bundles together from the menu of one of their cards', async () => {
  await start(true);
  await mark('b1'); await mark('b2');
  await act(async () => { fireEvent.contextMenu(card('b1')); });
  expect(screen.getByText('Verschieben, Sammlung und Lizenz gelten für alle 4 markierten Modelle.')).toBeInTheDocument();
  await click(screen.getByRole('button', { name: de.moveContextLabel }));
  await moveInto(await screen.findByRole('dialog'));
  await waitFor(() => expect(called('move_files_to_folder')).toEqual([{ folderId: 'dest', fileIds: ['1', '2', '4', '5'] }]));
});

it('moves a bundle with a marked single file together, and only its own members when the card is not marked', async () => {
  await start(true);
  await mark('b2');
  await click(within(screen.getByText('Gamma.stl').closest('[data-model-id]') as HTMLElement).getByRole('checkbox'));
  await act(async () => { fireEvent.contextMenu(card('b2')); });
  await click(screen.getByRole('button', { name: de.moveContextLabel }));
  await moveInto(await screen.findByRole('dialog'));
  await waitFor(() => expect(called('move_files_to_folder')).toEqual([{ folderId: 'dest', fileIds: ['3', '4', '5'] }]));
  // A card outside the selection acts on its own members.
  await act(async () => { fireEvent.contextMenu(card('b1')); });
  expect(screen.queryByText(/markierten Modelle/)).toBeNull();
});

it('adds all members of a bundle and the rest of the selection to a collection from the card menu', async () => {
  await start(true);
  await mark('b1'); await mark('b2');
  await act(async () => { fireEvent.contextMenu(card('b2')); });
  await click(screen.getByRole('button', { name: de.addToCollectionLabel }));
  await click(within(document.querySelector('[data-navigation-menu]') as HTMLElement).getByRole('button', { name: 'Garten' }));
  await waitFor(() => expect(called('add_files_to_collection')).toEqual(
    ['1', '2', '4', '5'].map(id => ({ collectionId: 'c1', fileIds: [id] }))));
});

it('adds the members of a single unmarked bundle card to a collection', async () => {
  await start(true);
  await act(async () => { fireEvent.contextMenu(card('b1')); });
  await click(screen.getByRole('button', { name: de.addToCollectionLabel }));
  await click(within(document.querySelector('[data-navigation-menu]') as HTMLElement).getByRole('button', { name: 'Garten' }));
  await waitFor(() => expect(called('add_files_to_collection')).toEqual(['1', '2'].map(id => ({ collectionId: 'c1', fileIds: [id] }))));
});

it('deselects what a web move moved and keeps the files that failed marked', async () => {
  await start(true);
  failing = ['5'];
  await mark('b1'); await mark('b2');
  await act(async () => { fireEvent.contextMenu(card('b1')); });
  await click(screen.getByRole('button', { name: de.moveContextLabel }));
  await moveInto(await screen.findByRole('dialog'));
  await waitFor(() => expect(called('move_files_to_folder')).toHaveLength(1));
  expect(folderOf).toEqual({ '1': 'dest', '2': 'dest', '4': 'dest' });
  await waitFor(() => expect(screen.getByText('1 ausgewählt')).toBeVisible());
});

it('clears the whole selection after a web move that succeeded completely', async () => {
  await start(true);
  await mark('b1'); await mark('b2');
  await act(async () => { fireEvent.contextMenu(card('b1')); });
  await click(screen.getByRole('button', { name: de.moveContextLabel }));
  await moveInto(await screen.findByRole('dialog'));
  await waitFor(() => expect(folderOf).toEqual({ '1': 'dest', '2': 'dest', '4': 'dest', '5': 'dest' }));
  await waitFor(() => expect(within(card('b1')).getByRole('checkbox')).not.toBeChecked());
  expect(within(card('b2')).getByRole('checkbox')).not.toBeChecked();
});

it('offers no "open in slicer" for bundles on the web', async () => {
  await start(true);
  await act(async () => { fireEvent.contextMenu(card('b1')); });
  expect(screen.getByRole('button', { name: de.moveContextLabel })).toBeInTheDocument();
  expect(screen.queryByText(de.viewerOpenSlicer)).not.toBeInTheDocument();
});
