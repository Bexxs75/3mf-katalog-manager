import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { act, fireEvent, render, screen } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { de } from '../i18n/de';
import { uiSettings } from '../lib/uiSettings';
import { ViewerColorSettings } from './ViewerColorSettings';

const MODE = '3mf-katalog-viewer-color-mode';
const COLOR = '3mf-katalog-viewer-custom-color';
const view = () => render(<LanguageProvider><ViewerColorSettings /></LanguageProvider>);

describe('ViewerColorSettings', () => {
  beforeEach(() => { uiSettings.setItem('3mf-katalog-language', 'de'); });
  afterEach(() => { uiSettings.removeItem(MODE); uiSettings.removeItem(COLOR); });

  it('defaults to the file colors and offers three choices', () => {
    view();
    expect(screen.getByRole('radio', { name: de.viewerColorModeFile })).toBeChecked();
    expect(screen.getByRole('radio', { name: de.viewerColorModeGray })).not.toBeChecked();
    expect(screen.getByRole('radio', { name: de.viewerColorModeCustom })).not.toBeChecked();
    expect(screen.getByText(de.viewerColorModeFileHelp)).toBeInTheDocument();
    expect(screen.queryByLabelText(de.viewerColorCustomHex)).toBeNull();
    expect(uiSettings.getItem(MODE)).toBeNull();
  });

  it('stores gray and explains that preview images stay unchanged', () => {
    view();
    fireEvent.click(screen.getByRole('radio', { name: de.viewerColorModeGray }));
    expect(uiSettings.getItem(MODE)).toBe('gray');
    expect(screen.getByText(de.viewerColorModeGrayHelp)).toHaveTextContent('Vorschaubilder');
  });

  it('takes a custom color by hex field and by keyboard-reachable swatch, and rejects invalid text', () => {
    view();
    fireEvent.click(screen.getByRole('radio', { name: de.viewerColorModeCustom }));
    const hex = screen.getByLabelText(de.viewerColorCustomHex);
    fireEvent.change(hex, { target: { value: '#3366CC' } });
    expect(uiSettings.getItem(COLOR)).toBe('#3366cc');
    fireEvent.change(hex, { target: { value: '#33' } });
    expect(uiSettings.getItem(COLOR)).toBe('#3366cc');
    expect(hex).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByRole('status')).toHaveTextContent(de.viewerColorCustomInvalid);
    const swatch = screen.getAllByRole('radio', { name: /^#/ })[0];
    fireEvent.click(swatch);
    expect(uiSettings.getItem(COLOR)).toBe(swatch.getAttribute('aria-label'));
  });

  it('shows the color in effect after leaving the field, also after an invalid entry in between', () => {
    view();
    fireEvent.click(screen.getByRole('radio', { name: de.viewerColorModeCustom }));
    const hex = screen.getByLabelText(de.viewerColorCustomHex) as HTMLInputElement;
    fireEvent.change(hex, { target: { value: '#3366cc' } });
    fireEvent.change(hex, { target: { value: 'zz' } });
    fireEvent.blur(hex);
    expect(hex.value).toBe('#3366cc');
    expect(uiSettings.getItem(COLOR)).toBe('#3366cc');
    fireEvent.change(hex, { target: { value: 'zz' } });
    fireEvent.change(hex, { target: { value: '#3366CC' } });
    fireEvent.blur(hex);
    expect(hex.value).toBe('#3366cc');
    expect(uiSettings.getItem(COLOR)).toBe('#3366cc');
    expect(hex).toHaveAttribute('aria-invalid', 'false');
  });

  it('moves through the palette with the arrow keys as one tab stop', () => {
    view();
    fireEvent.click(screen.getByRole('radio', { name: de.viewerColorModeCustom }));
    const swatches = screen.getAllByRole('radio', { name: /^#/ });
    expect(swatches.filter(node => node.tabIndex === 0)).toHaveLength(1);
    swatches[0].focus();
    fireEvent.keyDown(swatches[0], { key: 'ArrowRight' });
    expect(uiSettings.getItem(COLOR)).toBe(swatches[1].getAttribute('aria-label'));
    expect(swatches[1]).toHaveFocus();
    expect(swatches[1]).toBeChecked();
    expect(swatches[1].tabIndex).toBe(0);
    expect(swatches[0].tabIndex).toBe(-1);
    fireEvent.keyDown(swatches[1], { key: 'ArrowLeft' });
    fireEvent.keyDown(swatches[0], { key: 'ArrowLeft' });
    expect(swatches[swatches.length - 1]).toHaveFocus();
    fireEvent.keyDown(swatches[swatches.length - 1], { key: 'Home' });
    expect(swatches[0]).toHaveFocus();
  });

  it('adopts a change made elsewhere', () => {
    view();
    act(() => { uiSettings.setItem(MODE, 'gray'); });
    expect(screen.getByRole('radio', { name: de.viewerColorModeGray })).toBeChecked();
  });
});
