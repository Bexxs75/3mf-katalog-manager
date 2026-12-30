import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
import { LanguageProvider } from '../i18n/LanguageContext';
import { de } from '../i18n/de';
import { UnreachableRemovalDialog } from '../components/UnreachableRemovalDialog';
import { authenticationFailed, login } from './webSession';
import { fileOpsBatch } from './fileOps';
import { offerUnreachableRemoval } from './unreachableRemoval';
import { clearMetadataError, getMetadataError } from './metadataErrors';

let commands: string[]; let bodies: unknown[];
let deleted: unknown; let removal: (body: { fileIds: string[]; password?: string }) => Response | Promise<Response>;
const many = Array.from({ length: 50 }, (_, index) => String(index + 100));
beforeEach(async () => {
  commands = []; bodies = []; clearMetadataError();
  deleted = [{ id: '7', ok: false, kind: 'storage_offline' }, { id: '8', ok: true }, { id: '9', ok: false, kind: 'protected' }];
  removal = () => Response.json({ removed: 1 });
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: { body?: string }) => {
    if (!url.includes('/invoke/')) return Response.json({ authenticated: true, writable: true, fileOps: true, csrfToken: 'token' });
    const command = url.split('/invoke/')[1].split('?')[0];
    commands.push(command); bodies.push(init?.body ? JSON.parse(init.body) : null);
    if (command === 'delete_files') return Response.json(deleted);
    if (command === 'remove_files_from_catalog') return removal(JSON.parse(init!.body!));
    return Response.json([]);
  }));
  await login('password');
  render(<LanguageProvider><UnreachableRemovalDialog /></LanguageProvider>);
});
afterEach(() => { cleanup(); authenticationFailed(401); vi.unstubAllGlobals(); });
const count = (command: string) => commands.filter(name => name === command).length;

it('web: a declined question leaves the refused entry alone', async () => {
  const pending = fileOpsBatch('delete_files', ['7', '8', '9']);
  expect(await screen.findByRole('dialog', { name: de.unreachableRemoveTitle })).toHaveTextContent(de.unreachableRemoveStorage);
  fireEvent.click(screen.getByRole('button', { name: de.cancel }));
  await expect(pending).rejects.toBeTruthy();
  expect(count('remove_files_from_catalog')).toBe(0);
  expect(getMetadataError()).toContain(de.errStorageOffline);
});

it('web: after the confirmation only the entries of the unreachable storage leave the catalog', async () => {
  const pending = fileOpsBatch('delete_files', ['7', '8', '9']);
  await screen.findByRole('dialog', { name: de.unreachableRemoveTitle });
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  // The protected file is still refused; the offline one is no longer part of the refusal.
  await expect(pending).rejects.toBeTruthy();
  expect(count('delete_files')).toBe(1);
  expect(bodies[commands.indexOf('remove_files_from_catalog')]).toEqual({ fileIds: ['7'] });
  expect(getMetadataError()).not.toContain(de.errStorageOffline);
});

// The server removes 50 or more entries only with the password (`REMOVAL_PASSWORD_FROM`), like the bulk removal.
const removals = () => bodies.filter((_, index) => commands[index] === 'remove_files_from_catalog');
const password = () => screen.getByLabelText(de.webFilePassword);
const refusePassword = () => { removal = body => body.password === 'secret' ? Response.json({ removed: 50 }) : Response.json({ kind: body.password ? 'password_invalid' : 'password_required', message: 'x', expected: true }, { status: 403 }); };

it('web: 50 unreachable entries leave the catalog only with the password, asked again after a wrong one', async () => {
  deleted = many.map(id => ({ id, ok: false, kind: 'storage_offline' })); refusePassword();
  const pending = fileOpsBatch('delete_files', many);
  expect(await screen.findByRole('dialog', { name: de.unreachableRemoveTitle })).toHaveTextContent(de.diskApplyPasswordHint.replace('{n}', '50'));
  expect(screen.getByRole('button', { name: de.removeCatalog })).toBeDisabled();
  fireEvent.change(password(), { target: { value: 'wrong' } });
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  expect(await screen.findByRole('alert')).toHaveTextContent('Das Passwort ist falsch.');
  expect(password()).toHaveValue('');
  fireEvent.change(password(), { target: { value: 'secret' } });
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  await pending;
  expect(removals()).toEqual([{ fileIds: many, password: 'wrong' }, { fileIds: many, password: 'secret' }]);
  expect(screen.queryByRole('dialog')).toBeNull();
});

it('web: a declined password question removes nothing', async () => {
  deleted = many.map(id => ({ id, ok: false, kind: 'storage_offline' })); refusePassword();
  const pending = fileOpsBatch('delete_files', many);
  await screen.findByRole('dialog', { name: de.unreachableRemoveTitle });
  fireEvent.change(password(), { target: { value: 'wrong' } });
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  await screen.findByRole('alert');
  fireEvent.click(screen.getByRole('button', { name: de.cancel }));
  await expect(pending).rejects.toBeTruthy();
  expect(removals()).toHaveLength(1);
});

it('web: 49 entries need no password, and a forced password change is not answered with another question', async () => {
  const fewer = many.slice(1);
  deleted = fewer.map(id => ({ id, ok: false, kind: 'storage_offline' }));
  removal = () => Response.json({ code: 'password_change_required', message: 'webPasswordChangeRequired' }, { status: 403 });
  const pending = fileOpsBatch('delete_files', fewer);
  await screen.findByRole('dialog', { name: de.unreachableRemoveTitle });
  expect(screen.queryByLabelText(de.webFilePassword)).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  await expect(pending).rejects.toBeTruthy();
  expect(removals()).toEqual([{ fileIds: fewer }]);
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
});

it('web: only one removal runs at a time, also while the password is being checked, and the next one can ask afterwards', async () => {
  let refuse!: () => void;
  removal = () => new Promise(resolve => { refuse = () => resolve(Response.json({ kind: 'password_invalid', message: 'x', expected: true }, { status: 403 })); });
  const first = offerUnreachableRemoval(many);
  await screen.findByRole('dialog', { name: de.unreachableRemoveTitle });
  fireEvent.change(password(), { target: { value: 'wrong' } });
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  await waitFor(() => expect(removals()).toHaveLength(1));
  // The first request is still open: a second removal must not open its own question.
  await expect(offerUnreachableRemoval(['7'])).resolves.toEqual([]);
  expect(screen.queryByRole('dialog')).toBeNull();
  refuse();
  expect(await screen.findByRole('alert')).toHaveTextContent('Das Passwort ist falsch.');
  expect(password()).toHaveValue('');
  fireEvent.click(screen.getByRole('button', { name: de.cancel }));
  await expect(first).resolves.toEqual([]);
  // Released after a decline and after a failure.
  removal = () => Response.json({ kind: 'backup_failed', message: 'x', expected: false }, { status: 503 });
  const failing = offerUnreachableRemoval(['7']);
  fireEvent.click(await screen.findByRole('button', { name: de.removeCatalog }));
  await expect(failing).rejects.toMatchObject({ kind: 'backup_failed' });
  removal = () => Response.json({ removed: 1 });
  const next = offerUnreachableRemoval(['7']);
  fireEvent.click(await screen.findByRole('button', { name: de.removeCatalog }));
  await expect(next).resolves.toEqual(['7']);
});

it('web: a refused password is not asked again when the dialog is gone meanwhile, and nothing stays locked', async () => {
  let refuse!: () => void;
  removal = () => new Promise(resolve => { refuse = () => resolve(Response.json({ kind: 'password_invalid', message: 'x', expected: true }, { status: 403 })); });
  const first = offerUnreachableRemoval(many);
  await screen.findByRole('dialog', { name: de.unreachableRemoveTitle });
  fireEvent.change(password(), { target: { value: 'wrong' } });
  fireEvent.click(screen.getByRole('button', { name: de.removeCatalog }));
  await waitFor(() => expect(removals()).toHaveLength(1));
  cleanup(); refuse();
  await expect(first).rejects.toMatchObject({ kind: 'password_invalid' });
  render(<LanguageProvider><UnreachableRemovalDialog /></LanguageProvider>);
  removal = () => Response.json({ removed: 1 });
  const next = offerUnreachableRemoval(['7']);
  fireEvent.click(await screen.findByRole('button', { name: de.removeCatalog }));
  await expect(next).resolves.toEqual(['7']);
});
