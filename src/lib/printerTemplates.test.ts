import { describe, expect, it } from 'vitest';
import { groupTemplates, PRINTER_TEMPLATES, templateModel, templateName } from './printerTemplates';

describe('printer templates', () => {
  it('holds only the checked entries (53 filament, 21 resin)', () => {
    expect(PRINTER_TEMPLATES.filter(t => t.kind === 'filament')).toHaveLength(53);
    expect(PRINTER_TEMPLATES.filter(t => t.kind === 'resin')).toHaveLength(21);
  });
  it('groups filament before resin and manufacturers alphabetically', () => {
    const groups = groupTemplates('', null);
    const firstResin = groups.findIndex(g => g.kind === 'resin');
    expect(groups.slice(0, firstResin).every(g => g.kind === 'filament')).toBe(true);
    for (const kind of ['filament', 'resin'] as const) {
      const names = groups.filter(g => g.kind === kind).map(g => g.manufacturer);
      expect(names).toEqual([...names].sort((a, b) => a.localeCompare(b)));
    }
  });
  it('filters by words in manufacturer and model and by kind', () => {
    const hits = groupTemplates('bambu x1', 'filament').flatMap(g => g.items);
    expect(hits.length).toBeGreaterThan(0);
    expect(hits.every(t => t.manufacturer === 'Bambu Lab' && t.model.toLowerCase().includes('x1'))).toBe(true);
    expect(groupTemplates('bambu', 'resin')).toEqual([]);
    expect(groupTemplates('zzzz-none', null)).toEqual([]);
  });
  it('derives name and model without a variant list', () => {
    const t = PRINTER_TEMPLATES.find(x => x.model.includes(' / '))!;
    expect(templateModel(t)).not.toContain(' / ');
    expect(templateName(t).startsWith(t.manufacturer)).toBe(true);
  });
  it('suggests units only with a clear match, never for unknown kinds', () => {
    const h3c = PRINTER_TEMPLATES.find(t => t.model === 'H3C')!;
    expect(h3c.units).toEqual(['bambu_ams_3h']);
    expect(PRINTER_TEMPLATES.find(t => t.model === 'P3C')!.units).toEqual(['bambu_ams_3p']);
    expect(PRINTER_TEMPLATES.find(t => t.model === 'MK4S')!.units).toEqual(['prusa_mmu3']);
    expect(PRINTER_TEMPLATES.filter(t => t.kind === 'resin').every(t => t.units.length === 0)).toBe(true);
  });
});
