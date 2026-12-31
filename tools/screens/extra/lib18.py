"""Wiki-Bilder 0.17.0 (DE/EN).
    SHOT_LANG=de python3 docs17.py [name ...]  -> out-docs/<lang>/
Braucht Vite auf :1520 und Chromium auf :9433 (siehe BERICHT.md). Fixtures: fx-doc16-<lang>.json (build_fx_doc16.py)."""
import asyncio, json, os, sys
from pathlib import Path
from PIL import Image
import cdp
from cdp import Page, close_page


LANG = os.environ.get("SHOT_LANG", "de")
HERE = Path(__file__).parent
OUT = Path("/out/_png") / LANG
OUT.mkdir(parents=True, exist_ok=True)
FX = f"fx-doc20-{LANG}.json"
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


async def page(prefs=None, fixture=None, size=(cdp.W, cdp.H), patch=None, url=None):
    import urllib.request, websockets
    P16 = {"3mf-katalog-filament-kind": "filament", "3mf-katalog-setup-seen": "1", "3mf-katalog-dnd-tip-dismissed": "true", "3mf-katalog-last-seen-version": "0.20.0", "3mf-katalog-display-preference": "thumbnail"}
    fxd = json.loads((HERE / (fixture or FX)).read_text())
    fxd.update(patch or {})
    fx = json.dumps(fxd, ensure_ascii=False)
    mock = (HERE / "mockdoc20.js").read_text().replace("__FIXTURE__", fx).replace("__PREFS__", json.dumps({**P16, **PREFS, **(prefs or {})}))
    mock = "try{localStorage.clear()}catch(e){};" + mock   # kein Zustand zwischen den Aufnahmen
    req = urllib.request.Request("http://localhost:9433/json/new?about:blank", method="PUT")
    target = json.loads(urllib.request.urlopen(req).read())
    ws = await websockets.connect(target["webSocketDebuggerUrl"], max_size=2**28)
    p = Page(ws); p.target_id = target["id"]
    await p.send("Page.enable"); await p.send("Runtime.enable")
    await p.send("Emulation.setDeviceMetricsOverride", width=size[0], height=size[1], deviceScaleFactor=cdp.DPR, mobile=False)
    await p.send("Page.addScriptToEvaluateOnNewDocument", source=mock)
    await p.send("Page.navigate", url=url or cdp.APP_URL)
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
SPECIAL = {}
FIXT = {}
