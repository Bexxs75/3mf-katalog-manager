#!/usr/bin/env python3
"""Generate src/data/printerTemplates.json from the researched template list.

Usage: python3 tools/gen_printer_templates.py <katalog-vorlagen-gesamt-v2.json> [out.json]

Only entries with `geprueft == true` are taken over. Values that are missing in
the source stay null; nothing is guessed. `units` (suggested default units) is
set only when the source names exactly one compatible unit that maps to an
existing unit kind of the app.

Note: the Bambu Lab and Prusa Research entries were re-read from the official
manufacturer pages on 2026-12-13 and are maintained directly in the JSON
(`checkedAt` set); regenerating from the v2 research file would overwrite them.
"""
import json
import sys
from pathlib import Path

UNIT_MAP = {
    'AMS': 'bambu_ams', 'AMS lite': 'bambu_ams_lite', 'AMS 2 Pro': 'bambu_ams_2_pro',
    'AMS HT': 'bambu_ams_ht', 'AMS 3H': 'bambu_ams_3h', 'AMS 3P': 'bambu_ams_3p',
    'CFS': 'creality_cfs', 'MMU3': 'prusa_mmu3', 'ACE 2 Pro': 'anycubic_ace', 'ACE Pro': 'anycubic_ace',
}


def num(v):
    return int(v) if isinstance(v, (int, float)) and float(v).is_integer() else (v if isinstance(v, (int, float)) else None)


def bed(v):
    if v is None:
        return None
    return 'circle' if str(v).lower() in ('rund', 'kreisfoermig', 'kreisförmig', 'circle') else 'rect'


def entry(e, kind):
    units = []
    if kind == 'filament':
        kinds = [UNIT_MAP.get(u) for u in e.get('kompatible_einheiten') or []]
        if len(kinds) == 1 and kinds[0]:
            units = [kinds[0]]
    cat = e.get('kategorie') or ''
    return {
        'manufacturer': e['hersteller'], 'model': e['modell'], 'kind': kind,
        'category': 'resin-lcd' if 'LCD' in cat else ('resin' if kind == 'resin' else 'filament'),
        'bedXMm': num(e.get('bauraum_x_mm')), 'bedYMm': num(e.get('bauraum_y_mm')), 'bedZMm': num(e.get('bauraum_z_mm')),
        'bedShape': bed(e.get('bauplatte_form')),
        'source': e.get('quelle') or None, 'note': e.get('hinweis') or None, 'units': units,
        # Id of a picture in an optional picture pack (see crates/image-pack/README.md); only set with written permission.
        'imageId': e.get('bild_id') or None,
        'checkedAt': e.get('abrufdatum') or None,
    }


def main():
    src = json.loads(Path(sys.argv[1]).read_text(encoding='utf-8'))
    out = [entry(e, k) for k, key in (('filament', 'filament'), ('resin', 'resin')) for e in src[key] if e.get('geprueft') is True]
    out.sort(key=lambda t: (t['manufacturer'].lower(), t['model'].lower()))
    dest = Path(sys.argv[2] if len(sys.argv) > 2 else Path(__file__).resolve().parent.parent / 'src/data/printerTemplates.json')
    dest.write_text(json.dumps(out, ensure_ascii=False, indent=1) + '\n', encoding='utf-8')
    print(f'{len(out)} templates -> {dest}')


main()
