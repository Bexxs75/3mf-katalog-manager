import { expectLiteralInput } from '../test/expectLiteralInput';
import { chooseSelect } from '../test/select';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
import { ContextMenu } from './ContextMenu';
import { WebFileActions, webFileNameParts } from './WebFileActions';
import { LanguageProvider } from '../i18n/LanguageContext';
import { ImportLockContext } from '../hooks/ImportLockContext';
import { subscribeFileOpsApplied } from '../lib/fileOps';
import { useEffect, useState } from 'react';
import { authenticationFailed, getSession, login } from '../lib/webSession';
let calls: { command: string; args: Record<string, unknown> }[];
let enabled: boolean;
let confirmed: boolean;
let response: (command: string) => unknown;
beforeEach(async () => {
  localStorage.clear(); calls = []; enabled = true; confirmed = false;
  response = command => command === 'list_folders' ? [{ id: '42', name: 'Target', path: '/private/server', parentId: null }] : command === 'delete_files' || command === 'move_files_to_folder' ? [{ id: '7', ok: true }] : null;
  vi.stubGlobal('fetch', vi.fn(async (url: string, options?: RequestInit) => {
    if (!url.includes('/invoke/')) return Response.json({ authenticated: true, writable: true, fileOps: enabled, csrfToken: 'csrf', deleteConfirmed: confirmed });
    const command = url.split('/').pop()!; calls.push({ command, args: JSON.parse(String(options?.body)) });
    const result = response(command);
    // Like the server: remembered once a password was right, even if the operation then fails.
    if (String(options?.body).includes('"password"') && !(result instanceof Response && result.status === 403)) confirmed = true;
    return result instanceof Response ? result : Response.json(result);
  }));
  await login('test');
});
afterEach(() => { cleanup(); authenticationFailed(401); vi.unstubAllGlobals(); });
function mount(props: Partial<React.ComponentProps<typeof WebFileActions>> = {}) {
  return render(<LanguageProvider><WebFileActions fileIds={['7']} name="model.gcode.3mf" {...props} /></LanguageProvider>);
}
async function confirm(label: string) {
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: label }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
}
it('hides all actions without capability and makes no requests', async () => {
  enabled = false; await getSession(); mount(); expect(screen.queryByRole('button')).toBeNull(); expect(calls).toEqual([]);
});
it('requires confirmation and sends only a base name, preserving compound extension', async () => {
  mount(); fireEvent.click(screen.getByRole('button', { name: 'Umbenennen' }));
  expect(calls).toEqual([]); expect(screen.getByRole('textbox')).toHaveValue('model');
  expectLiteralInput(screen.getByRole('textbox'));
  fireEvent.change(screen.getByRole('textbox'), { target: { value: 'New' } }); await confirm('Umbenennen');
  expect(calls).toEqual([{ command: 'rename_file', args: { fileId: '7', name: 'New' } }]);
  expect(webFileNameParts('Test.GCODE.3MF')).toEqual({ base: 'Test', extension: '.GCODE.3MF' });
});
it.each(['mouse', 'keyboard'] as const)('moves by folder ID with a required existing destination (%s)', async mode => {
  mount(); fireEvent.click(screen.getByRole('button', { name: 'Verschieben' }));
  await waitFor(() => expect(screen.getByRole('combobox')).toBeEnabled());
  expect(within(screen.getByRole('dialog')).getByRole('button', { name: 'Verschieben' })).toBeDisabled();
  chooseSelect(screen.getByRole('combobox'), '42', mode); await confirm('Verschieben');
  expect(calls[calls.length - 1]).toEqual({ command: 'move_files_to_folder', args: { fileIds: ['7'], folderId: '42' } });
  expect(JSON.stringify(calls)).not.toContain('/private');
});
it('trashes only after confirmation', async () => {
  mount(); fireEvent.click(screen.getByRole('button', { name: 'In den Papierkorb' })); expect(calls).toEqual([]);
  await confirm('In den Papierkorb'); expect(calls[0]).toEqual({ command: 'delete_files', args: { fileIds: ['7'] } });
});
it('requires password and confirm true and explains files kept on disk', async () => {
  response = () => ({ kept_on_disk: true }); mount({ trash: true });
  fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
  const dialog = within(screen.getByRole('dialog'));
  expect(dialog.getByRole('button', { name: 'Endgültig löschen' })).toBeDisabled();
  fireEvent.change(dialog.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'secret' } });
  fireEvent.click(dialog.getByRole('button', { name: 'Endgültig löschen' }));
  await screen.findByText(/Die Datei bleibt auf dem Datenträger/);
  expect(calls[0]).toEqual({ command: 'delete_file_permanently', args: { fileId: '7', confirm: true, password: 'secret' } });
  expect(screen.queryByDisplayValue('secret')).toBeNull();
});
it('revokes an open confirmation without sending a write', async () => {
  mount({ trash: true }); fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'secret' } });
  await act(async () => { enabled = false; await getSession(); });
  expect(screen.getByRole('alert')).toHaveTextContent('nicht mehr verfügbar');
  expect(within(screen.getByRole('dialog')).getByRole('button', { name: 'Endgültig löschen' })).toBeDisabled();
  expect(screen.queryByDisplayValue('secret')).toBeNull(); expect(calls).toEqual([]);
});

it('restores only after confirmation', async () => {
  mount({ trash: true }); fireEvent.click(screen.getByRole('button', { name: 'Wiederherstellen' }));
  expect(calls).toEqual([]); await confirm('Wiederherstellen');
  expect(calls[0]).toEqual({ command: 'restore_file', args: { fileId: '7' } });
});
it('names the file in per-file failures and keeps the confirmation open', async () => {
  response = () => [{ id: '7', ok: false, kind: 'cross_device' }]; mount();
  fireEvent.click(screen.getByRole('button', { name: 'In den Papierkorb' }));
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'In den Papierkorb' }));
  expect(await screen.findByRole('alert')).toHaveTextContent('model.gcode.3mf: ');
  expect(screen.getByRole('dialog')).toBeInTheDocument();
});
it('loads trash count and bytes before password confirmation and uses the snapshot protocol', async () => {
  response = command => command === 'empty_trash_summary' ? { count: 1, bytes: 456, maxDeletedAt: '2026-10-01T00:00:00Z' }
    : command === 'empty_trash_start' ? { token: 'frozen', remaining: 1 } : { results: [{ id: '7', ok: true }], remaining: 0 };
  mount({ empty: true }); fireEvent.click(screen.getByRole('button', { name: 'Papierkorb leeren' }));
  await screen.findByText('Dateien / Bytes: 1 / 456');
  expect(calls.map(c => c.command)).toEqual(['empty_trash_summary']);
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'secret' } });
  await confirm('Papierkorb leeren');
  expect(calls[1]).toEqual({ command: 'empty_trash_start', args: { expectedCount: 1, maxDeletedAt: '2026-10-01T00:00:00Z', password: 'secret' } });
  expect(calls[2]).toEqual({ command: 'empty_trash_block', args: { token: 'frozen' } });
});

it('names the individually removed companion files, lets only them be emptied and confirms their number', async () => {
  response = command => command === 'empty_trash_summary' ? { count: 0, bytes: 0, maxDeletedAt: '2026-10-01T00:00:00Z', looseCompanionCount: 2, looseCompanionBytes: 20 }
    : command === 'empty_trash_start' ? { token: 'frozen', remaining: 2 } : { results: [{ id: 'c3', ok: true }, { id: 'c4', ok: true }], remaining: 0 };
  mount({ empty: true }); fireEvent.click(screen.getByRole('button', { name: 'Papierkorb leeren' }));
  await screen.findByText('und 2 einzeln entfernte Begleitdateien');
  expect(screen.getByText('Dateien / Bytes: 0 / 20')).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'secret' } });
  await confirm('Papierkorb leeren');
  expect(calls[1]).toEqual({ command: 'empty_trash_start', args: { expectedCount: 0, expectedCompanions: 2, maxDeletedAt: '2026-10-01T00:00:00Z', password: 'secret' } });
});
it('keeps the empty button disabled when nothing at all is in the trash', async () => {
  response = command => command === 'empty_trash_summary' ? { count: 0, bytes: 0, maxDeletedAt: null, looseCompanionCount: 0 } : null;
  mount({ empty: true }); fireEvent.click(screen.getByRole('button', { name: 'Papierkorb leeren' }));
  await screen.findByText('Dateien / Bytes: 0 / 0');
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'secret' } });
  expect(within(screen.getByRole('dialog')).getByRole('button', { name: 'Papierkorb leeren' })).toBeDisabled();
});

it('opens keyboard-requested trash confirmation without issuing a request', async () => {
  const closed = vi.fn();
  mount({ requestTrashConfirm: true, onConfirmationClosed: closed });
  expect(screen.getByRole('dialog')).toBeInTheDocument(); expect(calls).toEqual([]);
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Abbrechen' }));
  expect(closed).toHaveBeenCalledOnce(); expect(calls).toEqual([]);
});
it('refreshes a conflicting trash summary and requires a new confirmation', async () => {
  let summaries = 0;
  response = command => command === 'empty_trash_summary' ? { count: ++summaries, bytes: 456, maxDeletedAt: '2026-10-01T00:00:00Z' }
    : Response.json({ kind: 'conflict' }, { status: 409 });
  mount({ empty: true }); fireEvent.click(screen.getByRole('button', { name: 'Papierkorb leeren' }));
  await screen.findByText('Dateien / Bytes: 1 / 456');
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'secret' } });
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Papierkorb leeren' }));
  await screen.findByText('Dateien / Bytes: 2 / 456');
  // The password was right, only the snapshot was stale: a new confirmation by button is enough.
  await waitFor(() => expect(screen.queryByLabelText('Passwort zur Bestätigung')).toBeNull());
  expect(calls.map(c => c.command)).toEqual(['empty_trash_summary', 'empty_trash_start', 'empty_trash_summary']);
});

it('shows how many companion files the emptied trash takes along and warns about desktop entries', async () => {
  response = command => command === 'empty_trash_summary'
    ? { count: 2, bytes: 456, maxDeletedAt: '2026-10-01T00:00:00Z', companionCount: 3, blockedByCompanions: 1 } : {};
  mount({ empty: true }); fireEvent.click(screen.getByRole('button', { name: 'Papierkorb leeren' }));
  await screen.findByText('Dateien / Bytes: 2 / 456');
  expect(screen.getByText('davon 3 Begleitdateien im Papierkorb')).toBeInTheDocument();
  expect(screen.getByText(/1 Eintrag aus dem Desktop-Papierkorb kann hier nicht endgültig gelöscht werden/)).toBeInTheDocument();
});
it('adds no companion lines for a server without companion counts or with none', async () => {
  response = command => command === 'empty_trash_summary' ? { count: 1, bytes: 456, maxDeletedAt: '2026-10-01T00:00:00Z' } : {};
  mount({ empty: true }); fireEvent.click(screen.getByRole('button', { name: 'Papierkorb leeren' }));
  await screen.findByText('Dateien / Bytes: 1 / 456');
  expect(screen.queryByText(/Begleitdateien/)).toBeNull();
  expect(screen.queryByText(/Desktop-Papierkorb/)).toBeNull();
});

it('keeps the permanent-delete dialog open after a wrong password, shows the error and refocuses an empty field', async () => {
  response = () => Response.json({ kind: 'password_invalid' }, { status: 403 }); mount({ trash: true });
  fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'wrong' } });
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Endgültig löschen' }));
  expect(await screen.findByRole('alert')).toHaveTextContent('Das Passwort ist falsch.');
  expect(screen.getByRole('dialog')).toBeInTheDocument();
  const field = screen.getByLabelText('Passwort zur Bestätigung');
  expect(field).toHaveValue('');
  await waitFor(() => expect(field).toHaveFocus());
  fireEvent.change(field, { target: { value: 'right' } });
  expect(within(screen.getByRole('dialog')).getByRole('button', { name: 'Endgültig löschen' })).toBeEnabled();
});
it('keeps the empty-trash dialog open after a wrong password', async () => {
  response = command => command === 'empty_trash_summary' ? { count: 1, bytes: 5, maxDeletedAt: '2026-10-01T00:00:00Z' } : Response.json({ kind: 'password_invalid' }, { status: 403 });
  mount({ empty: true }); fireEvent.click(screen.getByRole('button', { name: 'Papierkorb leeren' }));
  await screen.findByText('Dateien / Bytes: 1 / 5');
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'wrong' } });
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Papierkorb leeren' }));
  expect(await screen.findByText('Das Passwort ist falsch.')).toBeInTheDocument();
  expect(screen.getByRole('dialog')).toBeInTheDocument();
  await waitFor(() => expect(screen.getByLabelText('Passwort zur Bestätigung')).toHaveFocus());
});
it('disables destinations the server marks as no move target and says why', async () => {
  response = command => command === 'list_folders' ? [
    { id: '42', name: 'Target', path: '/p', parentId: null, moveTarget: true },
    { id: '43', name: 'Uploads', path: '/u', parentId: null, moveTarget: false },
    { id: '44', name: 'Old', path: '/o', parentId: null },
  ] : null;
  mount(); fireEvent.click(screen.getByRole('button', { name: 'Verschieben' }));
  await waitFor(() => expect(screen.getByRole('combobox')).toBeEnabled());
  fireEvent.click(screen.getByRole('combobox'));
  const blocked = await screen.findByRole('option', { name: /Uploads/ });
  expect(blocked).toHaveAttribute('aria-disabled', 'true');
  expect(blocked).toHaveTextContent('geschützt');
  expect(screen.getByRole('option', { name: 'Target (#42)' })).not.toHaveAttribute('aria-disabled', 'true');
  expect(screen.getByRole('option', { name: 'Old (#44)' })).not.toHaveAttribute('aria-disabled', 'true');
  expect(screen.getByText(/nicht als Ziel verfügbar|gelten nicht als Ziel/)).toBeInTheDocument();
});

it('keeps the permanent-delete dialog open when the surrounding panel drops its selection on every applied action', async () => {
  // Mirrors the detail panel: the app clears the selection (and so unmounts this panel) when an action touched the file.
  function Panel() {
    const [selected, setSelected] = useState<string | null>('7');
    useEffect(() => subscribeFileOpsApplied(ids => setSelected(prev => prev && ids.includes(prev) ? null : prev)), []);
    return selected ? <WebFileActions key={selected} fileIds={[selected]} name="model.gcode.3mf" trash /> : null;
  }
  response = () => Response.json({ kind: 'password_invalid' }, { status: 403 });
  render(<LanguageProvider><Panel /></LanguageProvider>);
  fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'wrong' } });
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Endgültig löschen' }));
  expect(await screen.findByRole('alert')).toHaveTextContent('Das Passwort ist falsch.');
  await new Promise(resolve => setTimeout(resolve, 300));
  expect(screen.getByRole('dialog')).toBeInTheDocument();
});


it('uses the shared model menu for multiple web files and confirms trash for all IDs', async () => {
  response = command => command === 'delete_files' ? [{ id: '7', ok: true }, { id: '8', ok: true }] : null;
  const toggleQueue = vi.fn();
  render(<LanguageProvider><ContextMenu x={0} y={0} onClose={vi.fn()} fileId="7" fileIds={['7', '8']} currentName="model.3mf"
    favorite={false} onToggleFavorite={vi.fn()} inQueue={false} printed={false} onToggleQueue={toggleQueue} onTogglePrintStatus={vi.fn()}
    onOpenInSlicer={vi.fn()} onDelete={vi.fn()} onRename={vi.fn()} /></LanguageProvider>);
  expect(screen.getByRole('button', { name: 'Herunterladen (2 Modelle)' })).toBeVisible();
  expect(screen.queryByRole('button', { name: /Umbenennen/ })).toBeNull();
  expect(screen.queryByRole('button', { name: /Slicer|Dateimanager|Als STL/ })).toBeNull();
  const trashButton = screen.getByRole('button', { name: 'In den Papierkorb (2 Modelle)' });
  expect(trashButton).toHaveAttribute('aria-keyshortcuts', 'Shift+Delete');
  fireEvent.keyDown(trashButton, { key: 'Delete', shiftKey: true });
  expect(calls).toEqual([]);
  await confirm('In den Papierkorb');
  expect(calls).toContainEqual({ command: 'delete_files', args: { fileIds: ['7', '8'] } });
});

it.each([19, 20])('asks for the extra tick from 20 files on before trashing %i web files (issue #100)', async n => {
  const ids = Array.from({ length: n }, (_, i) => String(i + 1));
  response = command => command === 'delete_files' ? ids.map(id => ({ id, ok: true })) : null;
  mount({ fileIds: ids, name: undefined });
  fireEvent.click(screen.getByRole('button', { name: 'In den Papierkorb' }));
  const dialog = within(screen.getByRole('dialog'));
  const submit = dialog.getByRole('button', { name: 'In den Papierkorb' });
  if (n >= 20) {
    expect(submit).toBeDisabled();
    fireEvent.click(submit);
    expect(calls).toEqual([]);
    fireEvent.click(dialog.getByRole('checkbox', { name: `Ja, alle ${n} Modelle in den Papierkorb legen` }));
    expect(submit).toBeEnabled();
  } else expect(dialog.queryByRole('checkbox')).toBeNull();
  await confirm('In den Papierkorb');
  expect(calls.filter(c => c.command === 'delete_files')).toHaveLength(1);
});

it('keeps the trash action locked during an import, also when it starts with the dialog open (R192-03)', async () => {
  const tree = (locked: boolean) => <LanguageProvider><ImportLockContext.Provider value={locked}><WebFileActions fileIds={['7']} name="model.gcode.3mf" /></ImportLockContext.Provider></LanguageProvider>;
  const { rerender, unmount } = render(tree(true));
  expect(screen.getByRole('button', { name: 'In den Papierkorb' })).toBeDisabled();
  unmount();
  const second = render(tree(false));
  fireEvent.click(screen.getByRole('button', { name: 'In den Papierkorb' }));
  second.rerender(tree(true));
  const confirmButton = within(screen.getByRole('dialog')).getByRole('button', { name: 'In den Papierkorb' });
  expect(confirmButton).toBeDisabled();
  fireEvent.click(confirmButton);
  expect(calls).toEqual([]); void rerender;
});
it('asks for the password only for the first permanent delete of a sign-in', async () => {
  response = () => ({ kept_on_disk: false });
  mount({ trash: true }); fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'secret' } });
  await confirm('Endgültig löschen');
  fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
  // The server is asked whether it still remembers the password; the field is there until it has answered.
  await waitFor(() => expect(screen.queryByLabelText('Passwort zur Bestätigung')).toBeNull());
  await confirm('Endgültig löschen');
  expect(calls[1]).toEqual({ command: 'delete_file_permanently', args: { fileId: '7', confirm: true } });
});
it('asks again when the server no longer remembers the password', async () => {
  response = () => ({ kept_on_disk: false });
  mount({ trash: true }); fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'secret' } });
  await confirm('Endgültig löschen');
  response = () => { confirmed = false; return Response.json({ kind: 'password_required' }, { status: 403 }); };
  fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Endgültig löschen' }));
  expect(await screen.findByLabelText('Passwort zur Bestätigung')).toBeInTheDocument();
});
it('takes the confirmation from the server, so another tab does not ask again', async () => {
  mount({ trash: true }); confirmed = true;
  fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
  await waitFor(() => expect(screen.queryByLabelText('Passwort zur Bestätigung')).toBeNull());
});
it('does not send a half-typed password once the field is gone', async () => {
  response = () => ({ kept_on_disk: false }); mount({ trash: true }); confirmed = true;
  fireEvent.click(screen.getByRole('button', { name: 'Endgültig löschen' }));
  fireEvent.change(screen.getByLabelText('Passwort zur Bestätigung'), { target: { value: 'hal' } });
  await waitFor(() => expect(screen.queryByLabelText('Passwort zur Bestätigung')).toBeNull());
  await confirm('Endgültig löschen');
  expect(calls[0]).toEqual({ command: 'delete_file_permanently', args: { fileId: '7', confirm: true } });
});
