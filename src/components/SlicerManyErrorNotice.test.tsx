import { beforeEach, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { SlicerManyErrorNotice } from './SlicerManyErrorNotice';
import { de } from '../i18n/de';

beforeEach(() => localStorage.setItem('3mf-katalog-language', 'de'));

it('shows nothing without an error', () => {
  render(<LanguageProvider><SlicerManyErrorNotice error={null} onClose={vi.fn()} /></LanguageProvider>);
  expect(screen.queryByRole('alert')).toBeNull();
});

it('says in plain words why nothing was opened and can be dismissed', () => {
  const onClose = vi.fn();
  render(<LanguageProvider><SlicerManyErrorNotice error={{ message: 'slicerOpenTooMany', unexpected: false, params: ['50'] }} onClose={onClose} /></LanguageProvider>);
  expect(screen.getByRole('alert')).toHaveTextContent(de.errSlicerOpenTooMany.replace('{0}', '50'));
  fireEvent.click(screen.getByRole('button', { name: de.bulkDeleteFailedDismiss }));
  expect(onClose).toHaveBeenCalled();
});
