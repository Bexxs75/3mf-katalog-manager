import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it } from 'vitest';
import { LanguageProvider } from '../i18n/LanguageContext';
import { de } from '../i18n/de';
import { TestBuildBanner } from './TestBuildBanner';

const renderBanner = (active: boolean) =>
  render(<LanguageProvider><TestBuildBanner active={active} /></LanguageProvider>);

describe('TestBuildBanner', () => {
  beforeEach(() => { window.localStorage.clear(); });

  it('renders nothing in a normal build', () => {
    const { container } = renderBanner(false);
    expect(container).toBeEmptyDOMElement();
  });

  it('shows the permanent strip and the one-time notice in a test build', () => {
    renderBanner(true);
    expect(screen.getByText(de.testBuildBar)).toBeVisible();
    expect(screen.getByRole('status')).toHaveTextContent(de.testBuildNotice);
  });

  it('hides the notice once acknowledged but keeps the strip', () => {
    const { unmount } = renderBanner(true);
    fireEvent.click(screen.getByRole('button', { name: de.testBuildNoticeClose }));
    expect(screen.queryByRole('status')).toBeNull();
    expect(screen.getByText(de.testBuildBar)).toBeVisible();
    unmount();
    renderBanner(true);
    expect(screen.queryByRole('status')).toBeNull();
  });
});
