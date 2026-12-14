import { expect } from 'vitest';

export function expectLiteralInput(field: HTMLElement) {
  expect(field).toHaveAttribute('spellcheck', 'false');
  expect(field).toHaveAttribute('autocorrect', 'off');
  expect(field).toHaveAttribute('autocapitalize', 'off');
}
