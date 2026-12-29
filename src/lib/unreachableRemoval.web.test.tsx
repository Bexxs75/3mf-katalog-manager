import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
import { LanguageProvider } from '../i18n/LanguageContext';
import { de } from '../i18n/de';
import { UnreachableRemovalDialog } from '../components/UnreachableRemovalDialog';
import { authenticationFailed, login } from './webSession';
import { fileOpsBatch } from './fileOps';
import { clearMetadataError, getMetadataError } from './metadataErrors';

let commands: string[]; let bodies: unknown[];
beforeEach(async () => {
  commands = []; bodies = []; clearMetadataError();
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: { body?: string }) => {
    if (!url.includes('/invoke/')) return Response.json({ authenticated: true, writable: true, fileOps: true, csrfToken: 'token' });
    const command = url.split('/invoke/')[1].split('?')[0];
    commands.push(command); bodies.push(init?.body ? JSON.parse(init.body) : null);
    if (command === 'delete_files') return Response.json([{ id: '7', ok: false, kind: 'storage_offline' }, { id: '8', ok: true }, { id: '9', ok: false, kind: 'protected' }]);
    if (command === 'remove_files_from_catalog') return Response.json({ removed: 1 });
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
  expect(bodies[commands.indexOf('remove_files_from_catalog')]).toMatchObject({ fileIds: ['7'] });
  expect(getMetadataError()).not.toContain(de.errStorageOffline);
});
