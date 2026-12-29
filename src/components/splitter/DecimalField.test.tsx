import { LanguageProviderWithDiagnostics } from '../../test/renderWithDiagnostics';
import { fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { describe, expect, it } from 'vitest';
import { DecimalField, parseDecimal } from './DecimalField';
import { show } from './testSupport';

describe('parseDecimal', () => {
  it('takes point and comma, and gives null for half-typed text', () => {
    expect(parseDecimal('39,15')).toBe(39.15);
    expect(parseDecimal('58.8')).toBe(58.8);
    expect(parseDecimal('-17.9')).toBe(-17.9);
    expect(parseDecimal('−17,9')).toBe(-17.9);
    expect(parseDecimal('.5')).toBe(0.5);
    expect(parseDecimal('1.')).toBe(1);
    expect(parseDecimal('1,')).toBe(1);
    for (const half of ['', '-', '+', '.', '1e3', 'abc', '1.2.3']) expect(parseDecimal(half)).toBeNull();
  });
});

describe('DecimalField', () => {
  const calls: number[] = [];
  let submitted = 0;
  function Host({ clampTo }: { clampTo?: [number, number] }) {
    const [value, setValue] = useState(5);
    return (
      <form onSubmit={e => { e.preventDefault(); submitted++; }}>
        <DecimalField id="f" value={value} onValue={n => { calls.push(n); setValue(clampTo ? Math.min(Math.max(n, clampTo[0]), clampTo[1]) : n); }} />
        <button type="button">elsewhere</button>
      </form>
    );
  }
  const input = () => document.getElementById('f') as HTMLInputElement;
  const type = (text: string) => { fireEvent.focus(input()); fireEvent.change(input(), { target: { value: text } }); };

  it('keeps half-typed text while typing and only commits complete numbers', () => {
    calls.length = 0;
    show(<Host />);
    type('-');
    expect(input().value).toBe('-');
    expect(calls).toEqual([]);
    type('-1');
    expect(input().value).toBe('-1');
    type('-17.');
    expect(input().value).toBe('-17.');
    type('-17.9');
    expect(input().value).toBe('-17.9');
    expect(calls).toEqual([-1, -17, -17.9]);
    fireEvent.blur(input());
    expect(input().value).toBe('-17,9');
  });

  it('accepts the point and the comma and keeps two decimals', () => {
    calls.length = 0;
    show(<Host />);
    type('58.8');
    expect(calls[calls.length - 1]).toBe(58.8);
    type('39,15');
    expect(calls[calls.length - 1]).toBe(39.15);
    fireEvent.blur(input());
    expect(input().value).toBe('39,15');
  });

  it('shows the normalised value after leaving, also when the parent clamped it', () => {
    show(<Host clampTo={[0.1, 100]} />);
    type('0');
    expect(input().value).toBe('0'); // not overwritten while typing, so "0.5" can still be typed
    type('0.5');
    expect(input().value).toBe('0.5');
    type('0');
    fireEvent.blur(input());
    expect(input().value).toBe('0,1');
    type('abc');
    fireEvent.blur(input());
    expect(input()).toHaveValue('abc');
    expect(input()).toBeInvalid();
    expect(screen.getByRole('alert')).toBeInTheDocument();
  });

  it.each(['de', 'es', 'fr', 'en'])('settles both separators in %s without rounding the value', language => {
    localStorage.setItem('3mf-katalog-language', language);
    render(<LanguageProviderWithDiagnostics><Host /></LanguageProviderWithDiagnostics>);
    for (const text of ['3.125', '3,125']) {
      type(text);
      fireEvent.keyDown(input(), { key: 'Enter' });
      expect(input().value).toBe(language === 'en' ? '3.125' : '3,125');
      expect(calls[calls.length - 1]).toBe(3.125);
      fireEvent.blur(input());
      expect(input().value).toBe(language === 'en' ? '3.125' : '3,125');
    }
  });

  it('takes the value on Enter without submitting the form', () => {
    calls.length = 0; submitted = 0;
    show(<Host />);
    type('12,5');
    const notPrevented = fireEvent.keyDown(input(), { key: 'Enter' });
    expect(notPrevented).toBe(false);
    expect(submitted).toBe(0);
    expect(calls[calls.length - 1]).toBe(12.5);
    expect(input().value).toBe('12,5');
    expect(screen.getByRole('button', { name: 'elsewhere' })).toBeInTheDocument();
  });
});
