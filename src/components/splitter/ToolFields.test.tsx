import { fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics } from '../../test/renderWithDiagnostics';
import { de } from '../../i18n/de';
import { en } from '../../i18n/en';
import { es } from '../../i18n/es';
import { fr } from '../../i18n/fr';
import { NumberField } from './ToolFields';
import { show } from './testSupport';

function Host({ changed, submit }: { changed: (n: number) => void; submit: () => void }) {
  const [value, setValue] = useState(4.5);
  return <form onSubmit={e => { e.preventDefault(); submit(); }}>
    <NumberField label="Size" min={4} max={5} step={0.05} value={value}
      onChange={n => { changed(n); setValue(n); }} />
    <button>Save</button>
  </form>;
}

it.each([['de', de], ['en', en], ['es', es], ['fr', fr]] as const)('validates drafts and formats decimals in %s', (lang, dictionary) => {
  localStorage.setItem('3mf-katalog-language', lang);
  const changed = vi.fn();
  const submit = vi.fn();
  render(<LanguageProviderWithDiagnostics><Host changed={changed} submit={submit} /></LanguageProviderWithDiagnostics>);
  const input = screen.getByRole<HTMLInputElement>('textbox');
  const type = (value: string) => fireEvent.change(input, { target: { value } });
  const save = () => fireEvent.click(screen.getByRole('button'));
  expect(input.value).toBe(lang === 'en' ? '4.5' : '4,5');
  for (const draft of ['', '-', 'abc', '3,95', '5.1']) {
    type(draft);
    expect(input.value).toBe(draft);
    if (['', '-', 'abc'].includes(draft)) expect(changed).toHaveBeenLastCalledWith(NaN);
    expect(input.validationMessage).toBe(dictionary.splitInvalidNumber);
    save();
    expect(submit).not.toHaveBeenCalled();
  }
  type('4,');
  expect(input.value).toBe('4,');
  type('4,5');
  expect(changed).toHaveBeenLastCalledWith(4.5);
  type('4.55');
  expect(changed).toHaveBeenLastCalledWith(4.55);
  fireEvent.blur(input);
  expect(input.value).toBe(lang === 'en' ? '4.55' : '4,55');
  save();
  expect(submit).toHaveBeenCalledOnce();
});

it('steps in both directions and clamps to the limits', () => {
  show(<Host changed={vi.fn()} submit={vi.fn()} />);
  const input = screen.getByRole('textbox');
  for (const [value, key, expected] of [['4,55', 'ArrowUp', '4,6'], ['4,6', 'ArrowDown', '4,55'], ['5', 'ArrowUp', '5'], ['4', 'ArrowDown', '4']]) {
    fireEvent.change(input, { target: { value } });
    fireEvent.keyDown(input, { key });
    expect(input).toHaveValue(expected);
  }
});

it('shows NaN as empty and respects read-only and disabled fields', () => {
  show(<>
    <NumberField label="Size" min={0} value={NaN} />
    <NumberField label="Gap" min={0} value={NaN} disabled onChange={vi.fn()} />
  </>);
  expect(screen.getByLabelText('Size')).toHaveValue('');
  expect(screen.getByLabelText('Size')).toHaveProperty('readOnly', true);
  expect(screen.getByLabelText('Gap')).toBeDisabled();
});

it('keeps an ignored invalid draft on blur and does not emit valid edits twice', () => {
  const change = vi.fn();
  show(<NumberField label="Size" min={0} value={4} onChange={change} />);
  const field = screen.getByLabelText('Size');
  fireEvent.change(field, { target: { value: 'abc' } });
  fireEvent.blur(field);
  expect(field).toHaveValue('abc');
  expect(screen.getByRole('alert')).toHaveTextContent(de.splitInvalidNumber);
  fireEvent.change(field, { target: { value: '4' } });
  fireEvent.blur(field);
  expect(screen.queryByRole('alert')).toBeNull();
  expect(change).toHaveBeenCalledTimes(2);
});
