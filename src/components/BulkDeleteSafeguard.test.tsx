import { useLayoutEffect, useRef } from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { expect, it } from 'vitest';
import { useBulkDeleteTick } from './BulkDeleteSafeguard';

function Confirmation({ count, dialog }: { count: number; dialog: string }) {
  const { needsTick, ticked, setTicked } = useBulkDeleteTick(count, dialog);
  const input = useRef<HTMLInputElement>(null);
  // Click as soon as the checkbox appears, before passive effects run.
  useLayoutEffect(() => { if (needsTick) input.current?.click(); }, [needsTick]);
  return needsTick ? <input ref={input} type="checkbox" checked={ticked} onChange={e => setTicked(e.target.checked)} /> : null;
}

it('keeps the first click and clears consent on either count or dialog changes', () => {
  const { rerender } = render(<Confirmation count={0} dialog="remove" />);
  rerender(<Confirmation count={20} dialog="remove" />);
  const box = screen.getByRole('checkbox');
  expect(box).toBeChecked();
  rerender(<Confirmation count={21} dialog="remove" />);
  expect(box).not.toBeChecked();
  fireEvent.click(box);
  expect(box).toBeChecked();
  rerender(<Confirmation count={21} dialog="trash" />);
  expect(box).not.toBeChecked();
});
