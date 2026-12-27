import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { LanguageProvider } from '../../i18n/LanguageContext';
import { DecimalField } from './DecimalField';

const field = (props: object) => render(<LanguageProvider><DecimalField id="f" value={5} {...props} /></LanguageProvider>);

describe('DecimalField hints', () => {
  it('writes the limit message under the field, not only into the native bubble', () => {
    field({ onValue: vi.fn(), constraints: { min: 0, max: 10, step: 1, message: 'out of range' } });
    fireEvent.change(screen.getByRole('textbox'), { target: { value: 'abc' } });
    expect(screen.getByRole('alert').textContent).toBe('out of range');
  });
  it('steps by 1 with the arrow keys when there are no limits', () => {
    const onValue = vi.fn();
    field({ onValue });
    fireEvent.keyDown(screen.getByRole('textbox'), { key: 'ArrowUp' });
    expect(onValue).toHaveBeenCalledWith(6);
  });
});
