"""Wiki/homepage motifs with a richer scene than the manifest recipes: the 0.17 and 0.20 scene scripts run on
today's screenshot tooling. These are the manifest entries under "excluded" with the reason pointing here.

    SHOT_LANG=de|en python tools/screens/extra/run.py [name ...]

Writes <out>/<lang>/<name>.png (SCREENS_EXTRA_OUT, default <temp dir>/screens-extra). Builds the app unless
SCREENS_DIST names a finished build. Same requirements as tools/screens/make.py. Hosts without an emoji font:
put NotoColorEmoji.ttf into tools/screens/extra/fonts/ (see fonts.conf).

Targets (scale to the size of the existing picture, save as WebP):
    wiki src/assets/<lang>/<name>.webp: modell-detailseite, papierkorb, katalog-liste, filter-sortierung,
        filament-spule-formular, festplatten-abgleich-dialog
    website bilder/[en/]detailseite.webp: dateifarben-vorschau
"""
import asyncio, json, os, sys, re, tempfile, types
from pathlib import Path
from PIL import Image
HERE = Path(__file__).resolve().parent
TOOL = HERE.parent
if (HERE / 'fonts').is_dir():
    os.environ.setdefault('FONTCONFIG_FILE', str(HERE / 'fonts.conf'))
sys.path.insert(0, str(TOOL))
import engine
import fixtures
from cdp import Browser
from server import Preview

LANG = os.environ.get('SHOT_LANG', 'de')
ONLY = set(sys.argv[1:])
OUT = Path(os.environ.get('SCREENS_EXTRA_OUT') or Path(tempfile.gettempdir()) / 'screens-extra') / LANG
OUT.mkdir(parents=True, exist_ok=True)
GEOM = {**json.loads((TOOL / 'fixtures' / 'geometry.json').read_text()), **json.loads((HERE / 'geometry.json').read_text())}
# the scene scripts read their catalog as a complete file next to them: build both from base + overlay
FXDIR = Path(tempfile.mkdtemp(prefix='screens-extra-fx-'))
for _l in ('de', 'en'):
    _o = json.loads((HERE / f'fx-{_l}.json').read_text())
    _g = _o['ops'].pop('__geometry', {}).get('merge', {})
    if _l == LANG:
        GEOM.update(_g)
    _d = fixtures.apply_ops(json.loads((TOOL / 'fixtures' / f"{_o['base']}.json").read_text()), _o['ops'])
    (FXDIR / f'fx-doc20-{_l}.json').write_text(json.dumps(_d))
STATE = {}

# ---- the old helper library, with page/save on today's engine ----
lib = (HERE / 'lib18.py').read_text()
a = lib.index('async def page(')
b = lib.index('async def nav(')
lib = lib[:a] + lib[b:]
lib = lib.replace('import cdp\nfrom cdp import Page, close_page\n', '').replace('/out/_png', str(HERE / 'out'))
lib = lib.replace('OUT = Path(str(HERE))', 'OUT = OUT')
ns = {'__name__': 'lib18', '__file__': str(HERE / 'lib18.py'), 'cdp': types.SimpleNamespace(W=1920, H=1080, DPR=1.5)}
exec(compile(lib, 'lib18', 'exec'), ns)
ns['OUT'] = OUT
ns['HERE'] = FXDIR
ns['LANG'] = LANG

async def page(prefs=None, fixture=None, size=(1920, 1080), patch=None, url=None):
    text = (FXDIR / (fixture or ns['FX'])).read_text()
    text = re.sub(r'0\.20\.0(?!\d)', '0.21.3', text)
    fx = json.loads(text)
    fx.update(patch or {})
    fx = json.loads(json.dumps(fx).replace('"0.20.0"', '"0.21.3"'))
    fx['__geometry'] = GEOM
    if url and 'window=settings' in url:
        fx['__window'] = 'settings'
    s = engine.Session(STATE['browser'], STATE['url'], engine.Scene('x', LANG, 'dark', size, 1.5, {}), {})
    extra = {"3mf-katalog-display-preference": "thumbnail", **ns['PREFS'], **(prefs or {})}
    p = await s.open(fx, extra, viewport=size)
    old_shot = p.shot
    async def shot(path=None):
        data = await old_shot()
        if path:
            Path(path).write_bytes(data)
        return data
    p.shot = shot
    p.session = s
    return p

async def close_page(p):
    await p.close()

async def save(p, name, crop=None):
    raw = OUT / f'.raw-{name}'
    await p.shot(raw)
    im = Image.open(raw).convert('RGB')
    if crop:
        x, y, w, h = [v * 1.5 for v in crop]
        im = im.crop((int(max(0, x)), int(max(0, y)), int(min(im.width, x + w)), int(min(im.height, y + h))))
    else:
        im = im.resize((1600, 900), Image.LANCZOS)
    im.save(OUT / name, optimize=True)
    raw.unlink()
    print('->', name, im.size)

ns.update(page=page, close_page=close_page, save=save)
mod = types.ModuleType('lib18'); mod.__dict__.update(ns); sys.modules['lib18'] = mod

def scenes(src, glb):
    exec(compile(src, 'scenes', 'exec'), glb)

# 0.17 motifs: everything between the helpers and main(), with the library above
d17 = (HERE / 'docs17.py').read_text()
d17 = d17[d17.index('async def settle('):d17.index('# ==== MAIN ====')]
g = {k: v for k, v in ns.items()}
g.update(json=json, asyncio=asyncio)
g17 = g
# 0.20 motifs override the 0.17 ones
d20 = (HERE / 'docs20.py').read_text()
d20 = d20[:d20.index("if __name__ ==")]
if LANG:
    pass
exec(compile(d17.replace('import asyncio as _a\n', '').replace('PATCH["ordner-umbenennen"] = _a.run(missing_patch())', 'PATCH["ordner-umbenennen"] = missing_patch_sync()'),
             'docs17', 'exec'), {**g17, 'missing_patch_sync': lambda: {"list_folders": [dict(f, missing=True) if f["name"] in ("Werkstatt", "Workshop") else f for f in json.loads((FXDIR / ns['FX']).read_text())["list_folders"]]}})
s17 = dict(mod.SCENES); size17 = dict(mod.SIZE); patch17 = dict(mod.PATCH); spec17 = dict(mod.SPECIAL)
g20 = {'__name__': 'docs20'}
scenes(d20.replace('from lib18 import *', 'from lib18 import *\nimport sys') , g20)

# ---- motifs whose controls changed since the old scripts ----
de = LANG == 'de'
TOOLBTN = "[...document.querySelectorAll('[aria-label=\"%s\"] button[aria-haspopup=menu]')]" % ('Aktionen für die Auswahl' if de else 'Actions for the selection')

async def toolbar_menu(p, idx):
    await p.js(f"{TOOLBTN}[{idx}].click()"); await asyncio.sleep(0.8)

async def click_item(p, text):
    return await p.js("""(() => { const b=[...document.querySelectorAll('[role=menuitem]')].find(e=>(e.textContent||'').trim().startsWith(%s) && e.getBoundingClientRect().width>0); if(!b) return false; b.click(); return true; })()""" % json.dumps(text))

async def menuitem(p, text):
    if text in ('Mehr', 'More'):
        return
    text = {'Verschieben …': 'Verschieben nach', 'Move …': 'Move to'}.get(text, text)
    if not await click_item(p, text):
        for idx in (1, 2, 0):
            await toolbar_menu(p, idx)
            if await click_item(p, text):
                break
            await toolbar_menu(p, idx)
        else:
            raise AssertionError(text)
    await asyncio.sleep(1.0)

async def m_bulk(p):
    await mod.overview(p); await g20['check_models'](p, g20['SEL3'])
    await toolbar_menu(p, 1)
    tb = await mod.rect(p, TOOLBTN.replace(' button[aria-haspopup=menu]', '') .replace('[...document.querySelectorAll(', 'document.querySelector(').rstrip(']').rstrip(')') + "')") if False else await mod.rect(p, TOOLBTN + "[0].closest('[role=toolbar]')")
    mn = await mod.rect(p, "document.querySelector('[role=menu]')")
    x0 = min(tb[0], mn[0]) - 10
    return {"crop": [x0, tb[1] - 8, max(760, mn[0] + mn[2] - x0 + 120), mn[1] + mn[3] - tb[1] + 20]}

async def m_move(p):
    await mod.overview(p); await g20['check_models'](p, g20['SEL3'][:2])
    await menuitem(p, 'Verschieben …' if de else 'Move …'); await asyncio.sleep(1.5)
    return mod.padded(await mod.rect(p, "document.querySelector('[role=dialog]')"), 24)

async def pick(p, combo_js, option):
    await p.js(f"({combo_js}).click()"); await asyncio.sleep(0.8)
    ok = await p.js("""(() => { const o=[...document.querySelectorAll('[role=option]')].find(e=>e.innerText.trim().includes(%s)); if(!o) return false; o.click(); return true; })()""" % json.dumps(option))
    assert ok, option
    await asyncio.sleep(0.8)

async def m_reason(p):
    await mod.nav(p, mod.T['mm']); await asyncio.sleep(2)
    assert await mod.btn(p, 'Prüfen' if de else 'Review'); await asyncio.sleep(2.5)
    combo = "[...document.querySelectorAll('[role=dialog] [role=combobox]')].filter(e=>/Kein Grund|No reason|Haftung|Adhesion|warping/i.test(e.innerText))"
    await pick(p, combo + "[0]", 'Haftung' if de else 'dhesion')
    await pick(p, combo.replace('Haftung|Adhesion|warping', 'xxxx') + "[0]", 'Sonstiges' if de else 'Other')
    await p.js("""(() => { const t=[...document.querySelectorAll('[role=dialog] textarea, [role=dialog] input[type=text], [role=dialog] input:not([type])')].pop(); if(!t) return; const set=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(t),'value').set; set.call(t, %s); t.dispatchEvent(new Event('input',{bubbles:true})); })()""" % json.dumps("Düse war beim Start zu kalt" if de else "Nozzle was too cold at the start"))
    await p.js("document.activeElement&&document.activeElement.blur()"); await asyncio.sleep(1.5)
    return mod.padded(await mod.rect(p, "document.querySelector('[role=dialog]')"), 24)

async def m_fit(p):
    await mod.overview(p)
    await pick(p, """[...document.querySelectorAll('[role=combobox]')].find(e=>e.getAttribute('aria-label')===%s)""" % json.dumps('Passt auf' if de else 'Fits'), 'Elegoo') if False else None
    combo = "[...document.querySelectorAll('[aria-label=\"%s\"] [role=combobox]')].pop()" % ('Aktive Filter' if de else 'Active filters')
    await pick(p, combo, 'Elegoo')
    r = await mod.rect(p, "document.querySelector('[aria-label=\"%s\"]')" % ('Aktive Filter' if de else 'Active filters'))
    return {"crop": [r[0], r[1], r[2], r[3]]}

async def m_source(p):
    await mod.overview(p)
    assert await mod.btn(p, mod.T['import_'], exact=False); await asyncio.sleep(0.6)
    await menuitem(p, 'Quellordner nach neuen' if de else 'Search source folders'); await asyncio.sleep(2.5)
    if not await p.js("!!document.querySelector('[role=dialog]')"):
        assert await mod.btn(p, 'Ansehen' if de else 'View'); await asyncio.sleep(1.5)
    return mod.padded(await mod.rect(p, "[...document.querySelectorAll('[role=dialog]')].pop()"), 24)

async def m_pm(p):
    await g20['pm_select'](p, 'Anycubic Kobra'); await asyncio.sleep(1)

async def m_shortcuts(p):
    await mod.overview(p)
    label = 'Tastenkürzel und Tipps' if de else 'Keyboard shortcuts and tips'
    assert await p.js(f"(() => {{ const b=[...document.querySelectorAll('button[aria-label], button[title]')].find(e=>/Tastenk|Keyboard|shortcut/i.test(e.getAttribute('aria-label')||e.title)); if(!b) return false; b.click(); return true; }})()")
    await asyncio.sleep(1.5)
    return mod.padded(await mod.rect(p, "[...document.querySelectorAll('[role=dialog]')].pop()"), 24)

async def settings_in_main(p, item):
    await asyncio.sleep(2)
    await mod.nav(p, mod.T['settings']); await asyncio.sleep(1)
    await p.js(f"document.querySelector('[data-settings-nav-item=\"{item}\"]').click()"); await asyncio.sleep(1)
    await p.js("document.querySelectorAll('details').forEach(d=>d.open=true)"); await asyncio.sleep(1)

async def m_channel(p):
    await settings_in_main(p, 'preRelease')
    ok = await p.js("""(() => { const c=[...document.querySelectorAll('[role=switch], input[type=checkbox]')].find(e=>/Release Candidate|Vorab|Pre-release/i.test(e.getAttribute('aria-label')||(e.closest('label')||e.parentElement).innerText)); if(!c) return false; c.click(); return true; })()""")
    assert ok, 'channel switch'
    await asyncio.sleep(1.5)
    return mod.padded(await mod.rect(p, "[...document.querySelectorAll('[role=dialog],[role=alertdialog]')].pop()"), 24)

async def m_inbox(p):
    await settings_in_main(p, 'slicerReports')
    ok = await p.js("""(() => { const b=[...document.querySelectorAll('button')].find(e=>/^(Neue Slicer-Dateien ansehen|View new slicer files|See new slicer files)/i.test((e.textContent||'').trim())); if(!b) return false; b.click(); return true; })()""")
    assert ok, 'inbox button'
    await asyncio.sleep(2)
    return mod.padded(await mod.rect(p, "[...document.querySelectorAll('[role=dialog]')].pop()"), 24)

async def m_import_list(p):
    await mod.overview(p)
    assert await mod.btn(p, mod.T['import_'], exact=False); await asyncio.sleep(0.6)
    assert await mod.btn(p, mod.T['files'], exact=False); await asyncio.sleep(0.8)
    base = mod.BASE + "/Downloads"
    names = ["Wandhalterung_v3.3mf", "Gehaeuse_Raspberry.3mf", "Luefterkanal.stl", "Kabelhalter.3mf", "Teelicht.3mf"] if de else ["Wall-Mount_v3.3mf", "Raspberry-Case.3mf", "Fan-Duct.stl", "Cable-Holder.3mf", "Tealight.3mf"]
    result = {"jobId": "demo-job", "source": "files", "state": "finished", "parentJobId": None, "jobError": None, "scanComplete": True, "placementRequired": False,
        "groups": {"imported": [{"path": f"{base}/{n}", "fileId": str(i + 1), "folderId": None} for i, n in enumerate(names)], "importedNotPlaced": [],
                   "duplicate": [{"path": f"{base}/{'Rakete' if de else 'Rocket'}.3mf", "kind": "hash", "existingFileId": "13"}],
                   "skipped": [{"path": f"{base}/{'defekt' if de else 'broken'}.stl", "reason": "invalid"}], "archive": []},
        "counts": {"imported": 5, "importedNotPlaced": 0, "duplicate": 1, "skipped": 1, "archive": 0, "known": 7}}
    prog = {"jobId": "demo-job", "state": "finished", "scanComplete": True, "total": 7, "found": 7, "done": 7, "inFlight": 0, "counts": result["counts"], "current": None, "elapsedMs": 8000}
    await p.js(f"window.__demoImportResult = {json.dumps(result)}; window.__demoImportProgress = {json.dumps(prog)}; window.__demoEmit('import://progress', {json.dumps(prog)}); window.__demoEmit('import://finished', {json.dumps(result)});")
    await asyncio.sleep(1.5)
    assert await p.js("""(() => { const b=[...document.querySelectorAll('button')].find(b=>(b.textContent||'').trim()==='Details' && b.getBoundingClientRect().y>60); if(!b) return false; b.click(); return true; })()""")
    await asyncio.sleep(1.2)
    return mod.padded(await mod.rect(p, "document.querySelector('[role=dialog]')"), 24)

LOCAL = {'auswahlleiste': m_bulk, 'verschieben-dialog': m_move, 'druckfehler-grund': m_reason, 'filter-passt-auf': m_fit, 'quellordner-dialog': m_source,
         'drucker-manager': m_pm, 'tastenkuerzel': m_shortcuts, 'update-kanal-warnung': m_channel, 'slicer-posteingang': m_inbox, 'import-ergebnisliste': m_import_list}
for _f in [f for f in s17.values()] + [f for f in mod.SCENES.values()]:
    _f.__globals__['menuitem'] = menuitem
g20['menuitem'] = menuitem
if LANG == 'en':
    # the app stores automatic tags in German and only translates the label; without this it shows no menu
    _DE = {"multipart": "mehrteilig", "large": "grossformat", "multicolor": "mehrfarbig", "small": "klein", "mini": "miniatur"}
    _fx = json.loads((FXDIR / 'fx-doc20-en.json').read_text())
    _fix = lambda tags: [_DE.get(t, t) for t in tags]
    mod.PATCH['tag-entfernen-menue'] = {"list_files": [{**f, "tags": _fix(f["tags"])} for f in _fx["list_files"]], "list_all_file_tags": {k: _fix(v) for k, v in _fx["list_all_file_tags"].items()}}

async def m_trashhint(p):
    await mod.overview(p)
    assert await mod.btn(p, 'Mit Festplatte abgleichen' if de else 'Sync with disk', exact=False); await asyncio.sleep(2.5)
    return mod.padded(await mod.rect(p, "[...document.querySelectorAll('[role=dialog]')].pop()"), 24)
mod.PATCH['abgleich-papierkorb-hinweis'] = {"scan_catalog_disk": {"newFiles": [], "newFolders": [], "missingFiles": [], "renamedFiles": [], "duplicateFiles": [], "missingFolders": [], "unreachableRoots": [], "unavailableRoots": [], "skippedPaths": [], "knownCopyCount": 0, "trashBlockedCount": 2}}

async def m_rm_catalog(p):
    await mod.overview(p); await asyncio.sleep(2)
    return {"crop": [0, 0, 1600, 1091]}

async def m_rm_material(p):
    await mod.nav(p, mod.T['mm']); await asyncio.sleep(2.5)

async def m_rm_ams(p):
    await mod.nav(p, mod.T['mm']); await asyncio.sleep(2.5)
    col = "[...document.querySelectorAll('*')].find(e=>e.children.length===0 && (e.textContent||'').trim().toUpperCase()===%s && e.getBoundingClientRect().x>1000)?.parentElement?.parentElement" % json.dumps('DRUCKER' if de else 'PRINTERS')
    r = await mod.rect(p, col)
    return {"crop": [r[0], r[1], 292, 551]}

LOCAL.update({'abgleich-papierkorb-hinweis': m_trashhint, 'rm-catalog': m_rm_catalog, 'rm-material': m_rm_material, 'rm-ams': m_rm_ams})
mod.SIZE['rm-catalog'] = (1600, 1091)
_pc = json.loads((FXDIR / ns['FX']).read_text()).get('list_printer_connections', [])
mod.PATCH['rm-ams'] = {"list_printer_connections": [{**c, "lastSyncedAt": 1788966139} if c.get('lastSyncedAt') else c for c in _pc]}

_fxd = json.loads((FXDIR / ns['FX']).read_text())
mod.PATCH['ordner-umbenennen'] = {"list_folders": [dict(f, missing=True) if f['name'] in ('Werkstatt', 'Workshop') else f for f in _fxd['list_folders']]}
# one build plate: with several plates and no per-plate sizes the app can only say "unknown" for a model that is too large for one of the printers
_POT = 'Pflanztopf' if de else 'Planter'
mod.PATCH['druckbett-pruefung'] = {"list_files": [{**f, "plateCount": 1} if f['name'].startswith(_POT) else f for f in _fxd['list_files']]}

mod.PATCH['filament-spule-formular'] = {**mod.PATCH.get('filament-spule-formular', {}), **patch17.get('filament-spule-formular', {}), "list_open_printer_jobs": []}

mod.SIZE['tastenkuerzel'] = (1920, 1500)

async def main():
    dist = os.environ.get('SCREENS_DIST')
    with Preview(Path(dist) if dist else None, rebuild=not dist) as pv, Browser() as browser:
        STATE.update(browser=browser, url=pv.url)
        g20['WIN_URL'] = pv.url + '?window=settings'
        failed = []
        wins = {"einstellungen-drucker": "printers", "dateien-weitergeben": "handover", "slicer-meldung": "slicerReports", "einstellungen-katalog": "storage", "einstellungen-wartung": "check", "einstellungen-info": "version", "fenster-schliessen": "program"}
        for name in [n for n in wins if n in ONLY]:
            try:
                async def after(p):
                    await p.js("document.querySelectorAll('details').forEach(x=>{x.open=true;})"); await asyncio.sleep(1)
                    r = await g20['rect'](p, "document.getElementById('settings-sec-%s').parentElement" % wins[name])
                    return g20['padded'](r, 14)
                await g20['run_win'](name, wins[name], after if name in ('einstellungen-drucker', 'fenster-schliessen', 'dateien-weitergeben', 'slicer-meldung') else None)
            except Exception as e:
                failed.append(name); print('!!', name, repr(e)[:400])
        for name in sorted(ONLY - set(wins)):
            fn = LOCAL.get(name) or mod.SCENES.get(name) or s17.get(name)
            if not fn:
                failed.append(name); print('!! no scene', name); continue
            src = mod if name in mod.SCENES else None
            special = mod.SPECIAL if src else spec17
            patch = mod.PATCH if src else patch17
            size = mod.SIZE if src else size17
            default = g20['DEFAULT_PATCH']
            p = None
            try:
                p = await page(special.get(name), fixture=mod.FIXT.get(name), patch={**default, **patch17.get(name, {}), **mod.PATCH.get(name, {})}, size=mod.SIZE.get(name) or size17.get(name, (1920, 1080)))
                await asyncio.sleep(1.0)
                r = await asyncio.wait_for(fn(p), 90)
                await p.send('Input.dispatchMouseEvent', type='mouseMoved', x=170, y=1068)
                await asyncio.sleep(0.6)
                errs = [c[:300] for c in p.console if c.startswith('error')][:2]
                unk = await p.js("JSON.stringify([...new Set(window.__demoUnknown||[])])")
                if errs or unk != '[]':
                    print(name, errs, unk)
                if not (r and r.get('skip')):
                    await save(p, name + '.png', **(r or {}))
            except Exception as e:
                failed.append(name); print('!!', name, repr(e)[:400])
                if p:
                    await save(p, 'FAIL-' + name + '.png')
            finally:
                if p:
                    await p.close()
        print('failed:', failed)

asyncio.run(main())
