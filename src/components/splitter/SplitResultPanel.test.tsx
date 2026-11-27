import { createRef } from 'react';
import { fireEvent, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { SplitResultPanel } from './SplitResultPanel';
import { show } from './testSupport';
import { de } from '../../i18n/de';

it('uses files order for selection and does not fabricate mesh statistics', () => {
  const onChosen = vi.fn();
  show(<SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', files: ['z.3mf', 'a.3mf'], connectorParts: [] }} chosen={new Set([0, 1])} onChosen={onChosen} name="" onName={vi.fn()} placeholder="Tower" link onLink={vi.fn()} saving={null} saved={null} error={null} />);
  fireEvent.click(screen.getByRole('checkbox', { name: /z\.3mf/ }));
  expect(onChosen).toHaveBeenCalledWith(new Set([1]));
  expect(screen.getByLabelText(de.splitLinkOriginal)).toBeChecked();
  expect(screen.queryByText(de.splitPartOpen)).toBeNull();
  expect(screen.queryByText(de.splitResultNotExact)).toBeNull();
});
