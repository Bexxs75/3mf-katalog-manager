import { describe, expect, it } from 'vitest';
import { renderHook } from '@testing-library/react';
import type { ReactNode } from 'react';
import { LanguageProviderWithDiagnostics } from '../../test/renderWithDiagnostics';
import { useNumberFormat } from './useFormat';

const wrapper = ({ children }: { children: ReactNode }) => <LanguageProviderWithDiagnostics>{children}</LanguageProviderWithDiagnostics>;

describe('useNumberFormat', () => {
  it('formats by the app language, not the system locale', () => {
    localStorage.setItem('3mf-katalog-language', 'de');
    expect(renderHook(() => useNumberFormat(), { wrapper }).result.current(1234.56, 1)).toBe('1.234,6');
    localStorage.setItem('3mf-katalog-language', 'en');
    expect(renderHook(() => useNumberFormat(), { wrapper }).result.current(1234.56, 1)).toBe('1,234.6');
  });
  it('can keep fixed decimals', () => {
    localStorage.setItem('3mf-katalog-language', 'de');
    expect(renderHook(() => useNumberFormat(), { wrapper }).result.current(9, 1, true)).toBe('9,0');
  });
});

it('removes the sign only when rounding to zero', () => {
  localStorage.setItem('3mf-katalog-language', 'de');
  const format = renderHook(() => useNumberFormat(), { wrapper }).result.current;
  expect(format(-0)).toBe('0');
  expect(format(-0.04, 1)).toBe('0');
  expect(format(-0.06, 1)).toBe('-0,1');
  expect(format(0.06, 1)).toBe('0,1');
});
