"""Wiki-Bilder 0.17.0 (DE/EN).
    SHOT_LANG=de python3 docs17.py [name ...]  -> out-docs/<lang>/
Braucht Vite auf :1420 und Chromium auf :9333 (siehe BERICHT.md). Fixtures: fx-doc16-<lang>.json (build_fx_doc16.py)."""
import asyncio, json, os, sys
from pathlib import Path
from PIL import Image
import cdp
from cdp import Page, close_page
from lib16 import open16

LANG = os.environ.get("SHOT_LANG", "de")
HERE = Path(__file__).parent
OUT = HERE / "out-docs17" / LANG
OUT.mkdir(parents=True, exist_ok=True)
FX = f"fx-doc17-{LANG}.json"
ONLY = set(sys.argv[1:])
BASE = "/srv/3D-Katalog" if LANG == "de" else "/srv/3D-Catalog"
PREFS = {"3mf-katalog-language": LANG, "3mf-katalog-base-dir": BASE, "3mf-katalog-theme": "dark"}
T = {
 "de": dict(rocket="Rakete", import_="Importieren", files="Dateien...", details="Details", list_="Liste", folder="Ordner", household="Haushalt", tags="TAGS",
            pm="Printer Manager", mm="Material Manager", settings="Einstellungen", trash="Papierkorb"),
 "en": dict(rocket="Rocket", import_="Import", files="Files...", details="Details", list_="List", folder="Folder", household="Household", tags="TAGS",
            pm="Printer Manager", mm="Material Manager", settings="Settings", trash="Trash"),
}[LANG]
NOSAVE_FIXED = None


async def page(prefs=None, fixture=None, size=(cdp.W, cdp.H), patch=None):
    import urllib.request, websockets
    from lib16 import PREFS as P16
    fxd = json.loads((HERE / (fixture or FX)).read_text())
    fxd.update(patch or {})
    fx = json.dumps(fxd, ensure_ascii=False)
    mock = (HERE / "mockdoc17.js").read_text().replace("__FIXTURE__", fx).replace("__PREFS__", json.dumps({**P16, **PREFS, **(prefs or {})}))
    mock = "try{localStorage.clear()}catch(e){};" + mock   # kein Zustand zwischen den Aufnahmen
    req = urllib.request.Request("http://localhost:9333/json/new?about:blank", method="PUT")
    target = json.loads(urllib.request.urlopen(req).read())
    ws = await websockets.connect(target["webSocketDebuggerUrl"], max_size=2**28)
    p = Page(ws); p.target_id = target["id"]
    await p.send("Page.enable"); await p.send("Runtime.enable")
    await p.send("Emulation.setDeviceMetricsOverride", width=size[0], height=size[1], deviceScaleFactor=cdp.DPR, mobile=False)
    await p.send("Page.addScriptToEvaluateOnNewDocument", source=mock)
    await p.send("Page.navigate", url=cdp.APP_URL)
    await p.wait_for("document.readyState === 'complete' && document.body.innerText.length > 50")
    await asyncio.sleep(1.5)
    return p

async def save(p, name, crop=None):
    raw = OUT / f".raw-{name}"
    await p.shot(raw)
    im = Image.open(raw).convert("RGB")
    if crop:
        x, y, w, h = [v * cdp.DPR for v in crop]
        im = im.crop((int(x), int(y), int(x + w), int(y + h)))
    im = im.resize((1600, 900), Image.LANCZOS) if not crop else im
    im.save(OUT / name, optimize=True)
    raw.unlink()
    print("->", OUT / name)

async def nav(p, label):
    ok = await p.js(f"""(() => {{ const b = document.querySelector('button[aria-label="{label}"]'); if (!b) return false; b.click(); return true; }})()""")
    assert ok, label
    await asyncio.sleep(1.2)

async def btn(p, text, exact=True, scope="document", maxx=None):
    cond = "(e.textContent||'').trim() === t" if exact else "(e.textContent||'').includes(t)"
    mx = f" && e.getBoundingClientRect().x < {maxx}" if maxx else ""
    ok = await p.js(f"""(() => {{ const t = {json.dumps(text)}; const all = [...{scope}.querySelectorAll('button, [role=button], [role=menuitem], [role=tab], a')].filter(e => {cond}{mx});
      const b = all[0]; if (!b) return false; b.click(); return true; }})()""")
    return ok

async def card_click(p, name, dbl=False):
    ok = await p.js(f"""(() => {{ const el = [...document.querySelectorAll('[data-model-id]')].find(e => (e.innerText||'').includes({json.dumps(name)}));
      if (!el) return false; el.click(); {"el.dispatchEvent(new MouseEvent('dblclick', {bubbles: true}));" if dbl else ""} return true; }})()""")
    assert ok, name
    await asyncio.sleep(1.5)

async def unknown(p):
    return await p.js("JSON.stringify([...new Set(window.__demoUnknown||[])])")

SCENES = {}
SIZE = {}
def scene(name):
    def deco(fn):
        SCENES[name] = fn
        return fn
    return deco


async def settle(p, seconds=4):
    await asyncio.sleep(seconds)

async def expand_tree(p):
    r = await p.js("""(() => { const el=[...document.querySelectorAll('*')].find(e=>e.children.length===0 && (e.innerText||'').trim()==%s && e.getBoundingClientRect().x<320);
      const c=el&&el.parentElement.children[0]; const b=c.getBoundingClientRect(); return [b.x+b.width/2, b.y+b.height/2]; })()""" % json.dumps(BASE.split("/")[-1]))
    await p.mouse(r[0], r[1]); await asyncio.sleep(0.8)
    await p.send("Input.dispatchMouseEvent", type="mouseMoved", x=1900, y=1070)
    await asyncio.sleep(0.4)

async def overview(p):
    await settle(p, 4)
    await expand_tree(p)

async def sidebar(p, text):
    for _ in range(30):
        ok = await p.js(f"""(() => {{ const el=[...document.querySelectorAll('*')].filter(e=>e.children.length<=2 && (e.textContent||'').trim().toUpperCase()==={json.dumps(text.upper())} && e.getBoundingClientRect().x<320).pop(); if(!el) return false; el.click(); return true; }})()""")
        if ok: break
        await asyncio.sleep(0.3)
    assert ok, text
    await asyncio.sleep(1.2)

async def seg(p, text):  # Ansichtsumschalter oben
    ok = await p.js(f"""(() => {{ const b=[...document.querySelectorAll('button')].find(e=>(e.textContent||'').trim()==={json.dumps(text)} && e.getBoundingClientRect().y<110); if(!b) return false; b.click(); return true; }})()""")
    assert ok, text
    await asyncio.sleep(1.5)

async def rect(p, js_find):
    return await p.js(f"""(() => {{ const el = {js_find}; if (!el) return null; const r = el.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; }})()""")

def padded(r, pad=16):
    return {"crop": [max(0, r[0]-pad), max(0, r[1]-pad), r[2]+2*pad, r[3]+2*pad]}

async def tab(p, text):
    ok = await p.js(f"""(() => {{ const b=[...document.querySelectorAll('button,[role=tab]')].find(e=>(e.textContent||'').trim()==={json.dumps(text)} && e.getBoundingClientRect().x<800); if(!b) return false; b.click(); return true; }})()""")
    assert ok, text
    await asyncio.sleep(1.2)
    await p.js('document.activeElement && document.activeElement.blur && document.activeElement.blur()')

SET_FIND = "[...document.querySelectorAll('*')].find(e=>e.children.length===0 && (e.innerText||'').trim().toUpperCase()===%s)?.parentElement"
async def unclamp(p):
    await p.js("""(() => { const pop=%s; if(!pop) return; const els=[pop,...pop.querySelectorAll('*')];
      for (const e of els){ const cs=getComputedStyle(e); if(/(auto|scroll|hidden)/.test(cs.overflowY) && e.scrollHeight>e.clientHeight+2){ e.style.overflow='visible'; e.style.maxHeight='none'; e.style.height='auto'; } }
      pop.style.maxHeight='none'; pop.style.height='auto'; })()""" % (SET_FIND % json.dumps(T["settings"].upper())))
    await asyncio.sleep(0.8)

async def settings_crop(p, tabname):
    await settle(p, 3); await nav(p, T["settings"]); await tab(p, tabname)
    await unclamp(p)
    r = await rect(p, SET_FIND % json.dumps(T["settings"].upper()))
    print("settings rect", r)
    return padded(r)


PATCH = {}

# Gesperrte Tags werden unter ihrem gespeicherten (deutschen, kleingeschriebenen) Namen geführt; die App übersetzt die Anzeige je Sprache.
PATCH["einstellungen-katalog"] = {"list_blocked_auto_tags": ["deckel", "vase"]}
SPECIAL = {}
LIGHT = set()
FIXT = {}
SCENES_PART = None

# ==== Motive ====

DIALOG = "document.querySelector('[role=dialog]')"

async def unclamp_dialog(p):
    await p.js("""(() => { const pop=document.querySelector('[role=dialog]'); if(!pop) return; const els=[pop,...pop.querySelectorAll('*')];
      for (const e of els){ const cs=getComputedStyle(e); if(/(auto|scroll|hidden)/.test(cs.overflowY) && e.scrollHeight>e.clientHeight+2){ e.style.overflow='visible'; e.style.maxHeight='none'; e.style.height='auto'; } }
      pop.style.maxHeight='none'; pop.style.height='auto'; })()""")
    await asyncio.sleep(0.8)

async def disk_sync(p):
    await settle(p, 3)
    await p.js("document.dispatchEvent(new Event('catalog-disk-sync-request'))")
    await p.wait_for("!!document.querySelector('[role=dialog]')", 15); await asyncio.sleep(1.2)

SIZE["festplatten-abgleich-dialog"] = (1920, 1900)
@scene("festplatten-abgleich-dialog")
async def m_abgleich(p):
    await disk_sync(p); await unclamp_dialog(p)
    return padded(await rect(p, DIALOG), 24)

SIZE["abgleich-papierkorb-hinweis"] = (1920, 1000)
PATCH["abgleich-papierkorb-hinweis"] = {"scan_catalog_disk": {"newFolders": [], "newFiles": [], "renamedFiles": [], "duplicateFiles": [], "missingFiles": [], "missingFolders": [], "unreachableRoots": [], "skippedPaths": [], "trashBlockedCount": 2}}
@scene("abgleich-papierkorb-hinweis")
async def m_abgleich_trash(p):
    await disk_sync(p)
    return padded(await rect(p, DIALOG), 24)

@scene("import-menue")
async def m_import_menu(p):
    await overview(p)
    assert await btn(p, T["import_"], exact=False); await asyncio.sleep(0.6)
    # Hinweis zu "Quellordner pruefen" zeigen: darauf zeigen
    r = await p.js("""(() => { const b=[...document.querySelectorAll('[role=menuitem]')].find(e=>/Quellordner|source folders/i.test(e.textContent)); const r=b.getBoundingClientRect(); return [r.x+r.width/2, r.y+r.height/2]; })()""")
    await p.send("Input.dispatchMouseEvent", type="mouseMoved", x=r[0], y=r[1]); await asyncio.sleep(0.8)
    m = await rect(p, "document.querySelector('[data-navigation-menu]')")
    b = await rect(p, "document.querySelector('[data-navigation-menu]').parentElement.querySelector('button')")
    x0, y0 = min(m[0], b[0]), min(m[1], b[1]); x1, y1 = max(m[0]+m[2], b[0]+b[2]), m[1]+m[3]
    return padded([x0, y0, x1-x0, y1-y0], 20)

SETP = "document.querySelector('[role=complementary][aria-label] aside')"
async def tab2(p, text):
    ok = await p.js(f"""(() => {{ const b=[...document.querySelectorAll('[role=tab]')].find(e=>(e.textContent||'').trim()==={json.dumps(text)}); if(!b) return false; b.click(); return true; }})()""")
    assert ok, text
    await asyncio.sleep(1.2)
    await p.js('document.activeElement && document.activeElement.blur && document.activeElement.blur()')

async def unclamp_el(p, find):
    await p.js("""(() => { const pop=%s; if(!pop) return; const els=[pop,pop.parentElement,...pop.querySelectorAll('*')];
      for (const e of els){ const cs=getComputedStyle(e); if(e===pop||e===pop.parentElement||(/(auto|scroll|hidden)/.test(cs.overflowY) && e.scrollHeight>e.clientHeight+2)){ e.style.overflow='visible'; e.style.maxHeight='none'; e.style.height='auto'; } }
      })()""" % find)
    await asyncio.sleep(0.8)

async def settings_panel(p, tabname):
    await settle(p, 3); await nav(p, T["settings"]); await tab2(p, tabname)
    await unclamp_el(p, SETP)
    r = await rect(p, SETP)
    bottom = await p.js("Math.max(...[...document.querySelector('[role=tabpanel]').querySelectorAll('*')].map(e=>e.getBoundingClientRect()).filter(b=>b.height>0).map(b=>b.bottom))")
    r[3] = bottom - r[1] + 8
    return padded(r, 12)

for _n in ("einstellungen-allgemein", "einstellungen-katalog", "einstellungen-info-update"): SIZE[_n] = (1920, 2400)
@scene("einstellungen-allgemein")
async def m_set_allg(p): return await settings_panel(p, {"de": "Allgemein", "en": "General"}[LANG])
@scene("einstellungen-katalog")
async def m_set_kat(p): return await settings_panel(p, {"de": "Katalog", "en": "Catalog"}[LANG])
@scene("einstellungen-info-update")
async def m_set_info(p): return await settings_panel(p, "Info")

@scene("filament-dashboard")
async def m_fil_dash(p):
    await nav(p, T["mm"]); await asyncio.sleep(2)

async def setval(p, find, value):
    ok = await p.js("""(() => { const i=%s; if(!i) return false; const s=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set; s.call(i, %s); i.dispatchEvent(new Event('input',{bubbles:true})); i.dispatchEvent(new Event('change',{bubbles:true})); return true; })()""" % (find, json.dumps(value)))
    assert ok, find
    await asyncio.sleep(0.3)

@scene("filament-spule-formular")
async def m_fil_form(p):
    await nav(p, T["mm"]); await asyncio.sleep(1)
    assert await btn(p, {"de": "Spule anlegen", "en": "Add spool"}[LANG], exact=False); await asyncio.sleep(1.5)
    ph = {"de": ("Material", "Hersteller", "Farbname"), "en": ("Material", "Manufacturer", "Color name")}[LANG]
    byph = lambda x: "[...document.querySelectorAll('input')].find(i=>i.placeholder==%s)" % json.dumps(x)
    await setval(p, byph(ph[0]), "PLA"); await setval(p, byph(ph[1]), "Sunlu"); await setval(p, byph(ph[2]), {"de": "Regenbogen", "en": "Rainbow"}[LANG])
    await setval(p, "document.querySelector('input[placeholder=\"#1a1a1a\"]')", "#E63946")
    assert await btn(p, "+ Farbe" if LANG == "de" else "+ Color", exact=False); await asyncio.sleep(0.5)
    await setval(p, "document.querySelector('input[aria-label=\"%s\"]')" % {"de": "Farbe 2", "en": "Color 2"}[LANG], "#2F6FB5")
    await p.js("document.activeElement && document.activeElement.blur()")
    await p.mouse(1700, 30); await asyncio.sleep(0.8)

@scene("filament-gruppe-aufgeklappt")
async def m_fil_group(p):
    await nav(p, T["mm"]); await asyncio.sleep(2)
    ok = await p.js("""(() => { const c=document.querySelector('[data-testid=group-card-4]'); const b=[...c.querySelectorAll('button')].find(e=>/Spulen anzeigen|Show spools/.test(e.textContent)); if(!b) return false; b.click(); return true; })()"""); assert ok
    await asyncio.sleep(1)
    r = await rect(p, "document.querySelector('[data-testid=group-card-4]')")
    return padded(r, 14)

POT = {"de": "Pflanztopf", "en": "Planter"}[LANG]
BEDW = {"de": "Druckbett", "en": "Print bed"}[LANG]
BED_FIND = "(() => { const el=[...document.querySelectorAll('*')].find(e=>e.children.length===0 && (e.textContent||'').trim().toLowerCase()===%s.toLowerCase()); return el && (el.closest('section')||el.parentElement.parentElement); })()" % json.dumps(BEDW)
async def scroll_bed(p):
    print(await p.js("""(() => { const card=%s; if(!card) return 'keine Karte'; let sc=card.parentElement; while(sc && !(sc.scrollHeight>sc.clientHeight+5 && getComputedStyle(sc).overflowY!=='visible')) sc=sc.parentElement;
      if(!sc) return 'kein Scrollbereich'; const r=card.getBoundingClientRect(), s=sc.getBoundingClientRect(); sc.scrollTop += (r.bottom-s.bottom)+24; return sc.scrollTop; })()""" % BED_FIND))
    await asyncio.sleep(1)

@scene("modell-detailseite")
async def m_detail(p):
    await overview(p); await card_click(p, POT, dbl=True); await asyncio.sleep(3); await scroll_bed(p)

@scene("druckbett-pruefung")
async def m_bed(p):
    await overview(p); await card_click(p, POT, dbl=True); await asyncio.sleep(3); await scroll_bed(p)
    r = await rect(p, BED_FIND); print("bed", r)
    return {"crop": [r[0]-14, r[1]-14, 820, r[3]+28]}


@scene("begleitdateien")
async def m_comp(p):
    await overview(p); await card_click(p, POT, dbl=True); await asyncio.sleep(3)
    cf = "(() => { const el=[...document.querySelectorAll('*')].find(e=>e.children.length===0 && /^(begleitdateien|companion files)/i.test((e.textContent||'').trim())); return el && (el.closest('section')||el.parentElement.parentElement); })()"
    await p.js("""(() => { const card=%s; if(!card) return; let sc=card.parentElement; while(sc && !(sc.scrollHeight>sc.clientHeight+5 && getComputedStyle(sc).overflowY!=='visible')) sc=sc.parentElement;
      if(!sc) return; const r=card.getBoundingClientRect(), s=sc.getBoundingClientRect(); sc.scrollTop += (r.bottom-s.bottom)+24; })()""" % cf)
    await asyncio.sleep(1.5)
    r = await rect(p, cf); print("comp", r)
    return padded(r, 14)

@scene("filter-passt-auf")
async def m_fit_filter(p):
    await overview(p)
    ok = await p.js("""(() => { const sel=[...document.querySelectorAll('select')].find(s=>[...s.options].some(o=>/Elegoo/.test(o.text))); if(!sel) return false;
      const o=[...sel.options].find(o=>/Elegoo/.test(o.text)); const set=Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set; set.call(sel,o.value); sel.dispatchEvent(new Event('change',{bubbles:true})); return true; })()""")
    assert ok; await asyncio.sleep(1.5)
    return {"crop": [250, 48, 1060, 44]}


@scene("dateifarben-vorschau")
async def m_colors(p):
    await overview(p); await card_click(p, {"de": "Einplatinen", "en": "Board Enclosure"}[LANG], dbl=True); await asyncio.sleep(3)
    assert await btn(p, {"de": "3D-Ansicht", "en": "3D view"}[LANG]); await asyncio.sleep(4)


async def rclick(p, x, y):
    await p.send("Input.dispatchMouseEvent", type="mouseMoved", x=x, y=y)
    await p.send("Input.dispatchMouseEvent", type="mousePressed", x=x, y=y, button="right", clickCount=1)
    await p.send("Input.dispatchMouseEvent", type="mouseReleased", x=x, y=y, button="right", clickCount=1)
    await asyncio.sleep(1.0)

async def tree_item(p, name):
    r = await p.js("""(() => { const el=[...document.querySelectorAll('*')].find(e=>e.children.length===0 && (e.textContent||'').trim()===%s && e.getBoundingClientRect().x<320 && e.getBoundingClientRect().y>100); if(!el) return null; const b=el.getBoundingClientRect(); return [b.x+b.width/2, b.y+b.height/2]; })()""" % json.dumps(name))
    assert r, name
    return r

async def menuitem(p, text):
    ok = await p.js("""(() => { const b=[...document.querySelectorAll('[role=menuitem], button')].find(e=>((e.textContent||'').trim()===%s || ((e.textContent||'').trim().startsWith(%s) && e.getAttribute('role')==='menuitem')) && e.getBoundingClientRect().width>0); if(!b) return false; b.click(); return true; })()""" % (json.dumps(text), json.dumps(text)))
    assert ok, text
    await asyncio.sleep(1.0)

F = {"de": dict(haushalt="Haushalt", spiel="Spielzeug", werk="Werkstatt", rename="Umbenennen", trash="In den Papierkorb legen …", mehr="Mehr", move="Verschieben …", datum="Mit Datum umbenennen …"),
     "en": dict(haushalt="Household", spiel="Toys", werk="Workshop", rename="Rename", trash="Move to trash …", mehr="More", move="Move …", datum="Rename with date …")}[LANG]

@scene("ordner")
async def m_ordner(p):
    await overview(p); await seg(p, T["folder"]); await asyncio.sleep(2)

def folders_missing(lang_fx):
    return None
async def missing_patch():
    d = json.loads((HERE / FX).read_text())
    for f in d["list_folders"]:
        if f["name"] == F["werk"]: f["missing"] = True
    return {"list_folders": d["list_folders"]}
import asyncio as _a
PATCH["ordner-umbenennen"] = _a.run(missing_patch())

SIZE["ordner-umbenennen"] = (1920, 1080)
SPECIAL["ordner-umbenennen"] = {"3mf-katalog-sidebar-width": "310"}
@scene("ordner-umbenennen")
async def m_ordner_ren(p):
    await overview(p)
    x, y = await tree_item(p, F["haushalt"]); await rclick(p, x, y)
    await menuitem(p, F["rename"]); await asyncio.sleep(0.8)
    await p.js("document.activeElement && document.activeElement.tagName==='INPUT' && document.activeElement.select()")
    t = await rect(p, "document.querySelector('input[aria-label=\"%s\"]')" % {"de": "Neuer Ordnername", "en": "New folder name"}[LANG])
    print("input", t)
    return {"crop": [56, 118, 320, 350]}

@scene("ordner-papierkorb-dialog")
async def m_ordner_trash(p):
    await overview(p)
    x, y = await tree_item(p, F["spiel"]); await rclick(p, x, y)
    await menuitem(p, F["trash"]); await asyncio.sleep(1.5)
    return padded(await rect(p, "document.querySelector('[role=dialog],[role=alertdialog]')"), 24)

async def check_models(p, names):
    for n in names:
        ok = await p.js(f"""(() => {{ const el=[...document.querySelectorAll('[data-model-id]')].find(e=>(e.innerText||'').includes({json.dumps(n)})); const b=el&&el.querySelector('input[type=checkbox]'); if(!b) return false; b.click(); return true; }})()""")
        assert ok, n
        await asyncio.sleep(0.4)
    await asyncio.sleep(0.8)
SEL3 = {"de": ["Rakete", "Kreisel", "Spiralvase"], "en": ["Rocket", "Spinning Top", "Spiral Vase"]}[LANG]
TOOLBAR = "document.querySelector('[aria-label=\"%s\"]')" % {"de": "Aktionen für die Auswahl", "en": "Actions for the selection"}[LANG]

SIZE["auswahlleiste"] = (1500, 900)
@scene("auswahlleiste")
async def m_bulk(p):
    await overview(p); await check_models(p, SEL3)
    await menuitem(p, F["mehr"]); await asyncio.sleep(1)
    tb = await rect(p, TOOLBAR); mn = await rect(p, "document.querySelector('[role=menu]')"); print("toolbar", tb, "menu", mn)
    x0 = min(tb[0], mn[0]) - 10
    return {"crop": [x0, tb[1]-8, tb[0]+tb[2]-x0, mn[1]+mn[3]-tb[1]+20]}

@scene("verschieben-dialog")
async def m_move_dlg(p):
    await overview(p); await check_models(p, SEL3[:2])
    await menuitem(p, F["move"]); await asyncio.sleep(1.5)
    return padded(await rect(p, "document.querySelector('[role=dialog]')"), 24)

@scene("rueckgaengig-hinweis")
async def m_undo(p):
    await overview(p); await check_models(p, SEL3[:2])
    await menuitem(p, F["move"]); await asyncio.sleep(1.5)
    # Zielordner waehlen und bestaetigen
    await p.js("""(() => { const d=document.querySelector('[role=dialog]'); const it=[...d.querySelectorAll('[role=treeitem],button,li,div')].find(e=>e.children.length<=3 && (e.textContent||'').trim().startsWith(%s) ); if(it) it.click(); })()""" % json.dumps(F["werk"]))
    await asyncio.sleep(0.6)
    ok = await p.js("""(() => { const d=document.querySelector('[role=dialog]'); const b=[...d.querySelectorAll('button')].find(e=>(e.textContent||'').trim()===%s); if(!b||b.disabled) return false; b.click(); return true; })()""" % json.dumps({"de": "Verschieben", "en": "Move"}[LANG]))
    assert ok; await asyncio.sleep(1.5)
    f = "(() => { let e=[...document.querySelectorAll('button')].find(b=>(b.textContent||'').trim()===%s); while(e && getComputedStyle(e).position!=='fixed') e=e.parentElement; return e; })()" % json.dumps({"de": "Rückgängig", "en": "Undo"}[LANG])
    return padded(await rect(p, f), 16)


# Englische Namen der automatischen Tags wieder auf die gespeicherten (deutschen) Namen setzen: die App speichert sie deutsch und übersetzt nur die
# Anzeige; nur so erkennt sie ein Tag als automatisch (Menü am ✕).
_AUTO_EN = {"multipart": "mehrteilig", "mini": "miniatur", "large": "grossformat", "multicolor": "mehrfarbig", "small": "klein", "lid": "deckel", "drawer": "schublade", "hook": "haken", "wall mount": "wandhalterung", "keychain": "schlüsselanhänger", "toy": "spielzeug", "gear": "zahnrad", "tool": "werkzeug", "spare part": "ersatzteil", "lamp": "lampe"}
def _autotag_patch():
    fx = json.loads((HERE / "fx-doc20-en.json").read_text())
    fix = lambda tags: [_AUTO_EN.get(t, t) for t in tags]
    return {"list_files": [{**f, "tags": fix(f["tags"])} for f in fx["list_files"]],
            "list_all_file_tags": {k: fix(v) for k, v in fx["list_all_file_tags"].items()}}
if LANG == "en":
    PATCH["tag-entfernen-menue"] = _autotag_patch()

@scene("tag-entfernen-menue")
async def m_tagmenu(p):
    await overview(p); await card_click(p, POT); await asyncio.sleep(2.5)
    r = await p.js("""(() => { const b=document.querySelector('button[data-tag-remove][aria-haspopup=menu]'); if(!b) return null; b.scrollIntoView({block:'center'}); b.click(); return true; })()""")
    assert r, "kein Tag-Menue"; await asyncio.sleep(1.2)
    m = await rect(p, "document.querySelector('[role=menu][aria-label]').parentElement")
    area = await rect(p, "document.querySelector('[data-tag-list]')")
    print(m, area)
    x0 = min(m[0], area[0]); y0 = area[1]
    return {"crop": [x0-14, y0-34, max(m[0]+m[2], area[0]+area[2]) - x0 + 28, m[1]+m[3]-y0+50]}

@scene("quellordner-dialog")
async def m_source(p):
    await overview(p)
    assert await btn(p, T["import_"], exact=False); await asyncio.sleep(0.6)
    await menuitem(p, {"de": "Quellordner prüfen", "en": "Check source folders"}[LANG]); await asyncio.sleep(2)
    assert await btn(p, {"de": "Ansehen", "en": "View"}[LANG]); await asyncio.sleep(1.5)
    return padded(await rect(p, "document.querySelector('[role=dialog]')"), 24)

@scene("datum-umbenennen")
async def m_date(p):
    await overview(p); await check_models(p, SEL3)
    pre = [{"id": "13", "oldName": "Rakete.3mf", "newName": "2026-09-25_23-58_Rakete.3mf", "status": "rename"},
           {"id": "12", "oldName": "Kreisel.3mf", "newName": "2026-09-24_18-02_Kreisel.3mf", "status": "rename"},
           {"id": "1", "oldName": "2026-10-02_09-15_Spiralvase.3mf", "newName": "2026-10-02_09-15_Spiralvase.3mf", "status": "skip_has_prefix"}]
    if LANG == "en":
        pre[0].update(oldName="Rocket.3mf", newName="2026-09-25_23-58_Rocket.3mf"); pre[1].update(oldName="Spinning Top.3mf", newName="2026-09-24_18-02_Spinning Top.3mf")
        pre[2].update(oldName="2026-10-02_09-15_Spiral Vase.3mf", newName="2026-10-02_09-15_Spiral Vase.3mf")
    await p.js("window.__demoOver.preview_date_rename = %s" % json.dumps(pre))
    await menuitem(p, F["mehr"]); await asyncio.sleep(0.6)
    await menuitem(p, F["datum"]); await asyncio.sleep(2)
    return padded(await rect(p, "document.querySelector('[role=dialog]')"), 24)

# ==== MAIN ====
async def main():
    for name, fn in SCENES.items():
        if ONLY and name not in ONLY:
            continue
        pr = dict(SPECIAL.get(name, {}))
        FAILED = globals().setdefault('FAILED', [])
        if name in LIGHT: pr["3mf-katalog-theme"] = "light"
        p = await page(pr, fixture=FIXT.get(name), patch=PATCH.get(name), size=SIZE.get(name, (cdp.W, cdp.H)))
        try:
            await asyncio.sleep(1.0)
            r = await fn(p)
            await p.send('Input.dispatchMouseEvent', type='mouseMoved', x=170, y=1068)
            await asyncio.sleep(0.6)
            print(name, "console:", [c for c in p.console if not c.startswith("log") ][:5], "unknown:", await unknown(p))
            await save(p, name + '.png', **(r or {}))
        except Exception as ex:
            print('!!', name, repr(ex)); FAILED.append(name)
        finally:
            await close_page(p)

if __name__ == "__main__":
    asyncio.run(main())
