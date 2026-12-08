import { beforeEach, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { CreatorEditor } from './CreatorEditor';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { es } from '../i18n/es';
import { fr } from '../i18n/fr';

beforeEach(() => localStorage.clear());
const view = (props: Partial<React.ComponentProps<typeof CreatorEditor>> = {}) =>
  render(<LanguageProvider><CreatorEditor value={null} onSave={vi.fn().mockResolvedValue(undefined)} {...props} /></LanguageProvider>);

it('limits the input, saves the cleaned text and keeps the save button off until something changed', async () => {
  const onSave = vi.fn().mockResolvedValue(undefined);
  view({ value: 'Jane', onSave });
  const input = screen.getByRole('textbox', { name: 'Ersteller' });
  expect(input).toHaveAttribute('maxlength', '200');
  expect(input).toHaveValue('Jane');
  expect(screen.getByRole('button', { name: 'Ersteller speichern' })).toBeDisabled();
  fireEvent.change(input, { target: { value: '  Max\n Muster ' } });
  fireEvent.click(screen.getByRole('button', { name: 'Ersteller speichern' }));
  await waitFor(() => expect(onSave).toHaveBeenCalledWith('Max Muster'));
  await waitFor(() => expect(input).toHaveValue('Max Muster'));
});

it('saves on Enter and clears the creator with an empty text', async () => {
  const onSave = vi.fn().mockResolvedValue(undefined);
  view({ value: 'Jane', onSave });
  const input = screen.getByRole('textbox', { name: 'Ersteller' });
  fireEvent.change(input, { target: { value: '   ' } });
  fireEvent.submit(input.closest('form')!);
  await waitFor(() => expect(onSave).toHaveBeenCalledWith(null));
});

it('always allows saving in bulk mode (starts empty) and tells that empty removes', async () => {
  const onSave = vi.fn().mockResolvedValue(undefined);
  view({ bulk: true, onSave });
  expect(screen.getByText(de.creatorHint)).toBeVisible();
  expect(screen.getByRole('textbox')).toHaveAccessibleDescription(de.creatorHint);
  fireEvent.click(screen.getByRole('button', { name: 'Ersteller speichern' }));
  await waitFor(() => expect(onSave).toHaveBeenCalledWith(null));
});

it('shows a failure and permits a retry', async () => {
  const onSave = vi.fn().mockRejectedValueOnce(new Error('Disk full')).mockResolvedValue(undefined);
  view({ bulk: true, onSave });
  fireEvent.change(screen.getByRole('textbox'), { target: { value: 'Anna' } });
  fireEvent.click(screen.getByRole('button', { name: 'Ersteller speichern' }));
  expect(await screen.findByRole('alert')).toHaveTextContent('Disk full');
  expect(screen.getByRole('textbox')).toHaveValue('Anna');
  fireEvent.click(screen.getByRole('button', { name: 'Ersteller speichern' }));
  await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
  await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
});

it('reports unsaved text and renders nothing without a save handler', () => {
  const onDirtyChange = vi.fn();
  const { unmount } = view({ value: 'Jane', onDirtyChange });
  expect(onDirtyChange).toHaveBeenLastCalledWith(false);
  fireEvent.change(screen.getByRole('textbox'), { target: { value: 'Jane D' } });
  expect(onDirtyChange).toHaveBeenLastCalledWith(true);
  unmount();
  const { container } = view({ onSave: undefined });
  expect(container).toBeEmptyDOMElement();
});

it('has creator texts in all languages', () => {
  for (const translation of [de, en, es, fr]) {
    for (const key of ['creatorSet', 'creatorSave', 'creatorHint', 'creatorFilter', 'creatorFilterAll', 'bundleApplyCreator', 'bundleAppliedCreator'] as const) {
      expect(translation[key]).toBeTruthy();
    }
  }
});
