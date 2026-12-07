import { expect, it } from 'vitest';
import { render, screen } from '@testing-library/react';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { ImageCredits } from './ImageCredits';
import { IMAGE_CREDITS } from '../lib/imageCredits';
import { de } from '../i18n/de';

it('ships without licensed images and says so', () => {
  localStorage.setItem('3mf-katalog-language', 'de');
  expect(IMAGE_CREDITS).toEqual([]);
  render(<LanguageProvider><ImageCredits /></LanguageProvider>);
  expect(screen.getByText(de.infoImageCreditsTitle)).toBeInTheDocument();
  expect(screen.getByText('Keine lizenzierten Bilder enthalten.')).toBeInTheDocument();
});

it('lists source, license and the resize note of each entry from the data', () => {
  localStorage.setItem('3mf-katalog-language', 'en');
  render(<LanguageProvider><ImageCredits credits={[
    { title: 'Example printer', author: 'A. Author', source: 'https://commons.example.org/file/1', license: 'CC BY 4.0', licenseUrl: 'https://creativecommons.org/licenses/by/4.0/' },
    { title: 'Unsafe', source: 'javascript:alert(1)', license: 'Permission' },
  ]} /></LanguageProvider>);
  expect(screen.queryByText('No licensed images included.')).toBeNull();
  expect(screen.getByRole('link', { name: 'commons.example.org' })).toHaveAttribute('href', 'https://commons.example.org/file/1');
  expect(screen.getByRole('link', { name: 'CC BY 4.0' })).toBeInTheDocument();
  expect(screen.getAllByText('Change: resized')).toHaveLength(2);
  expect(screen.getByText('javascript:alert(1)').tagName).not.toBe('A');
});
