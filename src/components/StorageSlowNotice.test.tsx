import { act, render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { LanguageProvider } from '../i18n/LanguageContext';
import { de } from '../i18n/de';
import { StorageSlowNotice } from './StorageSlowNotice';

const bus = vi.hoisted(() => ({ send: undefined as undefined | ((event: { payload: boolean }) => void) }));
vi.mock('../lib/events', () => ({ listen: vi.fn(async (_name: string, handler: (event: { payload: boolean }) => void) => { bus.send = handler; return () => {}; }) }));

it('says that a slow operation goes on, only while it does', async () => {
  render(<LanguageProvider><StorageSlowNotice /></LanguageProvider>);
  expect(screen.queryByRole('status')).toBeNull();
  await act(async () => bus.send!({ payload: true }));
  expect(screen.getByRole('status')).toHaveTextContent(de.storageSlow);
  await act(async () => bus.send!({ payload: false }));
  expect(screen.queryByRole('status')).toBeNull();
});
