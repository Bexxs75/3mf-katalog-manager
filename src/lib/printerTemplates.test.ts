import { describe, expect, it } from 'vitest';
import { groupTemplates, PRINTER_TEMPLATES, templateModel, templateName } from './printerTemplates';

describe('printer templates', () => {
  it('holds the entries (51 filament, 21 resin)', () => {
    expect(PRINTER_TEMPLATES.filter(t => t.kind === 'filament')).toHaveLength(51);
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
    const hits = groupTemplates('bambu a1', 'filament').flatMap(g => g.items);
    expect(hits.length).toBeGreaterThan(0);
    expect(hits.every(t => t.manufacturer === 'Bambu Lab' && t.model.toLowerCase().includes('a1'))).toBe(true);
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
  it('every Bambu Lab and Prusa entry has a manufacturer source, full bed size and a check date', () => {
    const all = PRINTER_TEMPLATES.filter(t => t.manufacturer === 'Bambu Lab' || t.manufacturer === 'Prusa Research');
    // X1, X1 Carbon and X1E stay as unchecked entries: the store pages name no bed size for them.
    expect(all.filter(t => !t.checkedAt).map(t => t.model).sort()).toEqual(['X1', 'X1 Carbon', 'X1E']);
    const family = all.filter(t => t.checkedAt);
    expect(family.length).toBe(19);
    for (const t of family) {
      const host = new URL(t.source ?? 'about:blank').hostname;
      expect(['eu.store.bambulab.com', 'www.prusa3d.com'], t.model).toContain(host);
      expect(t.checkedAt, t.model).toMatch(/^\d{4}-\d{2}-\d{2}$/);
      expect([t.bedXMm, t.bedYMm, t.bedZMm].every(v => typeof v === 'number' && v > 0), t.model).toBe(true);
    }
  });
  it('keeps values re-read from the manufacturer pages on 2026-12-13', () => {
    const get = (m: string, model: string) => PRINTER_TEMPLATES.find(t => t.manufacturer === m && t.model === model)!;
    expect([get('Bambu Lab', 'H2D').bedZMm, get('Bambu Lab', 'H2C').bedZMm]).toEqual([325, 325]);
    expect(get('Bambu Lab', 'A1 mini').bedXMm).toBe(180);
    expect(PRINTER_TEMPLATES.some(t => t.model === 'H2D Pro' && t.manufacturer === 'Bambu Lab')).toBe(false);
    expect(get('Prusa Research', 'XL+').bedZMm).toBe(360);
  });
});
