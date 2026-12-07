import { render, screen } from '@testing-library/react';
import { expect, it } from 'vitest';
import { BuildPlateFit } from './BuildPlateFit';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { makeModelFile, makePrinter } from '../test/factories';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { es } from '../i18n/es';
import { fr } from '../i18n/fr';

it.each([['de', de], ['en', en], ['es', es], ['fr', fr]] as const)('renders multi-plate verdicts through %s keys', (language, t) => {
  localStorage.setItem('3mf-katalog-language', language);
  const model = makeModelFile({ dimensionsMm: [384.5, 445.2, 162], plateCount: 3, plateDimensions: [
    { number: 1, name: 'lithophane', dimensionsMm: [144, 108, 2.5] },
    { number: 2, name: 'photo frame', dimensionsMm: [28.5, 126, 162] },
    { number: 3, name: 'light guide plate', dimensionsMm: [108, 150, 1.4] },
  ] });
  render(<LanguageProvider><BuildPlateFit model={model} variant="compact" printers={[
    makePrinter({ id: 'fits', name: 'X1C' }), makePrinter({ id: 'short', name: 'Short', bedZMm: 150 }),
  ]} /></LanguageProvider>);
  const region = screen.getByRole('region', { name: t.plateFitHeading });
  expect(region).toHaveTextContent(t.plateFitPerPlate);
  expect(region).toHaveTextContent(t.plateFitAllPlates.replace('{count}', '3'));
  expect(region).toHaveTextContent(`${t.plateFitPlate.replace('{number}', '2')} “photo frame”`);
  expect(region).toHaveTextContent(t.plateFitTooHigh.replace('{mm}', '12'));
  expect(region).not.toHaveTextContent('384');
});

it.each([126, 126.00001])('rounds raw per-plate overshoots once (%s mm deep)', depth => {
  localStorage.setItem('3mf-katalog-language', 'de');
  const model = makeModelFile({ plateCount: 2, plateDimensions: [
    { number: 1, name: 'frame', dimensionsMm: [28.52, depth, 162.01] },
    { number: 2, name: null, dimensionsMm: [10, 10, 10] },
  ] });
  render(<LanguageProvider><BuildPlateFit model={model} variant="page" printers={[
    makePrinter({ bedXMm: 120, bedYMm: 120, bedZMm: 120 }),
  ]} /></LanguageProvider>);
  expect(screen.getByRole('region')).toHaveTextContent('6 mm zu tief, 42 mm zu hoch');
});

it('subtracts fractional bed sizes before rounding and localizes single-plate values', () => {
  localStorage.setItem('3mf-katalog-language', 'de');
  render(<LanguageProvider><BuildPlateFit model={makeModelFile({ dimensionsMm: [28.5, 126.04, 162.25] })} variant="page" printers={[
    makePrinter({ bedXMm: 119.96, bedYMm: 119.96, bedZMm: 120 }),
  ]} /></LanguageProvider>);
  expect(screen.getByRole('region')).toHaveTextContent('28,5 × 126 × 162,3 mm');
  expect(screen.getByRole('region')).toHaveTextContent('6,1 mm zu tief, 42,3 mm zu hoch');
});

const withFilaments = (...types: string[]) => makeModelFile({ dimensionsMm: [50, 50, 50], sliceInfo: {
  totalWeightG: 10, plates: [{ plateIndex: 1, weightG: 10, filaments: types.map(type => ({ type, color: null, usedG: 5, usedM: 2 })) }],
} });

it.each([['de', de], ['en', en], ['es', es], ['fr', fr]] as const)('warns about abrasive filament on a brass nozzle through %s keys, and only there', (language, t) => {
  localStorage.setItem('3mf-katalog-language', language);
  render(<LanguageProvider><BuildPlateFit model={withFilaments('PLA', 'PETG-CF')} variant="page" printers={[
    makePrinter({ id: 'soft', name: 'Brass One', nozzleMaterial: 'brass' }),
    makePrinter({ id: 'hard', name: 'Hard One', nozzleMaterial: 'hardened_steel' }),
    makePrinter({ id: 'none', name: 'Unset One' }),
  ]} /></LanguageProvider>);
  const warning = screen.getByRole('region', { name: t.abrasiveHeading });
  expect(warning).toHaveTextContent(t.abrasiveWarning.replace('{printer}', 'Brass One').replace('{filament}', 'PETG-CF'));
  expect(warning).not.toHaveTextContent('Hard One');
  expect(warning).not.toHaveTextContent('Unset One');
  // The fit verdict stays as it was: all three printers still fit.
  expect(screen.getByRole('region', { name: t.plateFitHeading })).toHaveTextContent('Hard One');
});

it('shows no abrasive hint for plain filament or without a soft nozzle', () => {
  localStorage.setItem('3mf-katalog-language', 'en');
  const { rerender } = render(<LanguageProvider><BuildPlateFit model={withFilaments('PLA')} variant="page" printers={[makePrinter({ nozzleMaterial: 'brass' })]} /></LanguageProvider>);
  expect(screen.queryByRole('region', { name: en.abrasiveHeading })).toBeNull();
  rerender(<LanguageProvider><BuildPlateFit model={withFilaments('PLA-CF')} variant="page" printers={[makePrinter({ nozzleMaterial: 'unknown' })]} /></LanguageProvider>);
  expect(screen.queryByRole('region', { name: en.abrasiveHeading })).toBeNull();
});

it('still warns for a brass printer that has no build volume entered', () => {
  localStorage.setItem('3mf-katalog-language', 'en');
  render(<LanguageProvider><BuildPlateFit model={withFilaments('PA-GF')} variant="compact" printers={[
    makePrinter({ name: 'No Bed', nozzleMaterial: 'brass', bedXMm: null, bedYMm: null, bedZMm: null }),
  ]} /></LanguageProvider>);
  expect(screen.getByRole('region', { name: en.abrasiveHeading })).toHaveTextContent('No Bed');
  expect(screen.queryByRole('region', { name: en.plateFitHeading })).toBeNull();
});
