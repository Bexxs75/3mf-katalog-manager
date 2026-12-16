import { fireEvent, render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { BulkCheckbox } from './BulkCheckbox';

it('enlarges only the hit area and keeps selection clicks inside the label', () => {
  const toggle = vi.fn();
  const open = vi.fn();
  render(<div onClick={open}><BulkCheckbox checked={false} onToggle={toggle} /></div>);
  const input = screen.getByRole('checkbox');
  const label = input.closest('label')!;
  expect(label).toHaveClass('w-7', 'h-7', '-m-1.5', 'items-center', 'justify-center');
  expect(input.parentElement).toHaveClass('w-4', 'h-4');
  fireEvent.click(label);
  expect(toggle).toHaveBeenCalledOnce();
  expect(open).not.toHaveBeenCalled();
});

it.each([
  { checked: false, mixed: false, filled: 'false' },
  { checked: true, mixed: false, filled: 'true' },
  { checked: false, mixed: true, filled: 'true' },
])('exposes the forced-colours fill for checked=$checked and mixed=$mixed', ({ checked, mixed, filled }) => {
  render(<BulkCheckbox checked={checked} mixed={mixed} onToggle={vi.fn()} />);
  const box = screen.getByRole('checkbox').parentElement!;
  expect(box).toHaveClass('bulk-checkbox');
  expect(box).toHaveAttribute('data-filled', filled);
  expect(!!box.querySelector('path')).toBe(filled === 'true');
});
