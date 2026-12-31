"""Wiki-Bilder 0.18.0 (DE/EN).  SHOT_LANG=de ./py.sh docs18.py [name ...]  -> out/<lang>/<name>.png (danach publish18.py -> webp)"""
from lib18 import *
import lib18

DEFAULT_PATCH = {"get_upgrade_notice": None, "list_slicer_reports": []}

# --- aus docs17 uebernommen ---
async def menuitem(p, text):
    ok = await p.js("""(() => { const b=[...document.querySelectorAll('[role=menuitem], button')].find(e=>((e.textContent||'').trim()===%s || ((e.textContent||'').trim().startsWith(%s) && e.getAttribute('role')==='menuitem')) && e.getBoundingClientRect().width>0); if(!b) return false; b.click(); return true; })()""" % (json.dumps(text), json.dumps(text)))
    assert ok, text
    await asyncio.sleep(1.0)

F = {"de": dict(haushalt="Haushalt", spiel="Spielzeug", werk="Werkstatt", rename="Umbenennen", trash="In den Papierkorb legen …", mehr="Mehr", move="Verschieben …", datum="Mit Datum umbenennen …"),
     "en": dict(haushalt="Household", spiel="Toys", werk="Workshop", rename="Rename", trash="Move to trash …", mehr="More", move="Move …", datum="Rename with date …")}[LANG]

async def check_models(p, names):
    for n in names:
        ok = await p.js(f"""(() => {{ const el=[...document.querySelectorAll('[data-model-id]')].find(e=>(e.innerText||'').includes({json.dumps(n)})); const b=el&&el.querySelector('input[type=checkbox]'); if(!b) return false; b.click(); return true; }})()""")
        assert ok, n
        await asyncio.sleep(0.4)
    await asyncio.sleep(0.8)
SEL3 = {"de": ["Rakete", "Kreisel", "Spiralvase"], "en": ["Rocket", "Spinning Top", "Spiral Vase"]}[LANG]
TOOLBAR = "document.querySelector('[aria-label=\"%s\"]')" % {"de": "Aktionen für die Auswahl", "en": "Actions for the selection"}[LANG]


DIALOG = "document.querySelector('[role=dialog]')"
HAND = {"de": "Handyständer", "en": "Phone Stand"}[LANG]

async def unclamp_dialog(p):
    await p.js("""(() => { const pop=document.querySelector('[role=dialog]'); if(!pop) return; const els=[pop,...pop.querySelectorAll('*')];
      for (const e of els){ const cs=getComputedStyle(e); if(/(auto|scroll|hidden)/.test(cs.overflowY) && e.scrollHeight>e.clientHeight+2){ e.style.overflow='visible'; e.style.maxHeight='none'; e.style.height='auto'; } }
      pop.style.maxHeight='none'; pop.style.height='auto'; })()""")
    await asyncio.sleep(0.8)

async def card_rect(p, name):
    return await rect(p, "[...document.querySelectorAll('[data-model-id]')].find(e => (e.innerText||'').includes(%s))" % json.dumps(name))

@scene("buendel-karte")
async def s_bk(p):
    await overview(p)
    r = await card_rect(p, HAND); print("card", r)
    return {"crop": [max(0, r[0]-230), r[1]-20, 3*r[2]+90, r[3]+40]}


T18 = {
 "de": dict(pd=r"^Druckdaten \(", po=r"^Plattenübersicht", bundle="Bündeln …", size="Dateigröße", target="Zieldrucker", gcode="G-Code", resin="Resin", dup="Duplikate", settings="Einstellungen"),
 "en": dict(pd=r"^Print data \(", po=r"^Plate overview", bundle="Bundle …", size="File size", target="Target printer", gcode="G-code", resin="Resin", dup="Duplicates", settings="Settings"),
}[LANG]

def leaf(rx):
    return "[...document.querySelectorAll('*')].filter(e=>e.children.length===0 && new RegExp(%s,'i').test((e.textContent||'').trim()) && e.getBoundingClientRect().width>0)" % json.dumps(rx)
def sect_js(rx):
    return "(() => { const el=%s[0]; return el && (el.closest('section')||el.parentElement.parentElement); })()" % leaf(rx)
async def scroll_to(p, find, pad=24):
    print(await p.js("""(() => { const card=%s; if(!card) return 'keine Karte'; let sc=card.parentElement; while(sc && !(sc.scrollHeight>sc.clientHeight+5 && getComputedStyle(sc).overflowY!=='visible')) sc=sc.parentElement;
      if(!sc) return 'kein Scrollbereich'; const r=card.getBoundingClientRect(), s=sc.getBoundingClientRect(); sc.scrollTop += (r.top-s.top)-%d; return sc.scrollTop; })()""" % (find, pad)))
    await asyncio.sleep(1.2)

BOARD = {"de": "Einplatinen", "en": "Board Enclosure"}[LANG]

@scene("druckdaten-karte")
async def s_dk(p):
    await overview(p); await card_click(p, BOARD, dbl=True); await asyncio.sleep(3)
    f = sect_js(T18["pd"]); await scroll_to(p, f)
    r = await rect(p, f); r2 = await rect(p, f[:-1] + ".nextElementSibling") if False else await rect(p, "(() => { const c=" + f + "; return c.nextElementSibling; })()"); print("pd", r, r2)
    await p.js("document.activeElement&&document.activeElement.blur&&document.activeElement.blur()")
    return {"crop": [r[0]-14, r[1]-14, r[2] + 28, r2[1] + r2[3] - r[1] + 28]}

@scene("plattenuebersicht")
async def s_po(p):
    await overview(p); await card_click(p, BOARD, dbl=True); await asyncio.sleep(3)
    f = sect_js(T18["pd"]); await scroll_to(p, f)
    ok = await p.js("""(() => { const b=[...document.querySelectorAll('button')].find(e=>new RegExp(%s,'i').test((e.textContent||'').trim())); if(!b) return false; b.click(); return true; })()""" % json.dumps(T18["po"]))
    assert ok; await asyncio.sleep(2.5)
    return padded(await rect(p, DIALOG), 24)

@scene("buendel-dialog")
async def s_bd(p):
    await overview(p); await check_models(p, SEL3)
    await menuitem(p, F["mehr"]); await asyncio.sleep(0.6)
    await menuitem(p, T18["bundle"]); await asyncio.sleep(2)
    await unclamp_dialog(p)
    return padded(await rect(p, DIALOG), 24)

@scene("buendel-panel")
async def s_bp(p):
    await overview(p); await card_click(p, HAND); await asyncio.sleep(2.5)

async def sort_by(p, label):
    ok = await p.js("""(() => { const b=[...document.querySelectorAll('button')].find(e=>/^(Name|Importdatum|Import date|Dateigröße|File size)/.test((e.textContent||'').trim()) && e.getBoundingClientRect().y<80 && e.getBoundingClientRect().x<700); if(!b) return false; b.click(); return true; })()""")
    assert ok, "sort"; await asyncio.sleep(0.8)
    assert await menuitem_any(p, label), label; await asyncio.sleep(1.0)
    assert await menuitem_any(p, label); await asyncio.sleep(0.8)
    await p.send("Input.dispatchKeyEvent", type="keyDown", key="Escape", code="Escape", windowsVirtualKeyCode=27); await p.send("Input.dispatchKeyEvent", type="keyUp", key="Escape", code="Escape", windowsVirtualKeyCode=27); await asyncio.sleep(1)
async def menuitem_any(p, text):
    return await p.js("""(() => { const b=[...document.querySelectorAll('[role=menuitem],[role=option],[role=menuitemradio],button,li')].find(e=>(e.textContent||'').trim().startsWith(%s) && e.getBoundingClientRect().width>0 && e.getBoundingClientRect().y>40); if(!b) return false; b.click(); return true; })()""" % json.dumps(text))

@scene("gcode-resin-karte")
async def s_gr(p):
    await overview(p); await sort_by(p, T18["size"])
    r = await card_rect(p, {"de": "Drache klein", "en": "Small Dragon"}[LANG]); print("first", r)
    return {"crop": [r[0]-14, r[1]-14, 4*(r[2]+16)+12, r[3]+28]}

@scene("druckdaten-filter")
async def s_df(p):
    await overview(p)
    assert await btn(p, T18["target"], exact=False); await asyncio.sleep(1)
    ok = await p.js("""(() => { const i=[...document.querySelectorAll('input[type=checkbox]')].find(e=>/Bambu Lab X1C/.test(e.parentElement.textContent)); if(!i) return false; i.click(); return true; })()"""); assert ok
    await asyncio.sleep(1)
    await p.send("Input.dispatchKeyEvent", type="keyDown", key="Escape", code="Escape", windowsVirtualKeyCode=27); await p.send("Input.dispatchKeyEvent", type="keyUp", key="Escape", code="Escape", windowsVirtualKeyCode=27); await asyncio.sleep(1)
    await p.js("document.activeElement&&document.activeElement.blur&&document.activeElement.blur()")
    return {"crop": [308, 48, 1612, 230]}

@scene("duplikate-gruppen")
async def s_dup(p):
    await overview(p); await sidebar(p, T18["dup"]); await asyncio.sleep(2)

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


TABS = {"de": dict(general="Allgemein", catalog="Katalog", slicer="Slicer & Dienste", maint="Wartung", info="Info"),
        "en": dict(general="General", catalog="Catalog", slicer="Slicers & services", maint="Maintenance", info="Info")}[LANG]
for _n in ("einstellungen-allgemein", "einstellungen-katalog", "einstellungen-slicer", "einstellungen-wartung", "einstellungen-info"): SIZE[_n] = (1920, 2600)
@scene("einstellungen-allgemein")
async def m_set_allg(p): return await settings_panel(p, TABS["general"])
@scene("einstellungen-katalog")
async def m_set_kat(p): return await settings_panel(p, TABS["catalog"])
@scene("einstellungen-slicer")
async def m_set_sl(p): return await settings_panel(p, TABS["slicer"])
@scene("einstellungen-wartung")
async def m_set_wa(p): return await settings_panel(p, TABS["maint"])
@scene("einstellungen-info")
async def m_set_in(p): return await settings_panel(p, TABS["info"])

SECT_TITLE = {"handover": {"de": "Dateien weitergeben", "en": "Passing files on"}[LANG], "close": {"de": "Beim Schließen des Fensters", "en": "When the window is closed"}[LANG],
              "reports": {"de": "Slicer", "en": "Slicer"}[LANG]}
async def section_shot(p, tabname, title_rx, extra=0):
    await settings_panel(p, tabname)
    f = "(() => { const rx=new RegExp(%s,'i'); const all=[...document.querySelectorAll('*')].filter(e=>rx.test((e.textContent||'').trim()) && e.getBoundingClientRect().width>0 && e.closest('[role=complementary]')); const el=all.filter(e=>![...e.children].some(c=>all.includes(c)))[0]; let e=el; while(e && e.tagName!=='SECTION') e=e.parentElement; return e || el.parentElement.parentElement; })()" % json.dumps(title_rx)
    r = await rect(p, f); print("sec", r)
    return padded(r, 14)

SIZE["dateien-weitergeben"] = (1920, 2600); SIZE["fenster-schliessen"] = (1920, 2600); SIZE["slicer-meldung"] = (1920, 2600)
@scene("dateien-weitergeben")
async def m_hand(p): return await section_shot(p, TABS["slicer"], "^" + SECT_TITLE["handover"])
@scene("fenster-schliessen")
async def m_close(p): return await section_shot(p, TABS["general"], "^" + SECT_TITLE["close"])
@scene("slicer-meldung")
async def m_srep(p):
    await settings_panel(p, TABS["slicer"])
    r = await rect(p, "(() => { const el=[...document.querySelectorAll('h2,h3,h4,div,span,p')].find(e=>/^(Meldungen vom Slicer|Messages from the slicer)/i.test((e.firstChild&&e.firstChild.nodeType===3?e.firstChild.textContent:'').trim())); let e=el; while(e && e.tagName!=='SECTION') e=e.parentElement; return e||el.parentElement.parentElement; })()")
    print("rep", r); return padded(r, 14)
SIZE["slicer-posteingang"] = (1920, 2600)
@scene("slicer-posteingang")
async def m_sinbox(p):
    await settings_panel(p, TABS["slicer"])
    ok = await p.js("""(() => { const b=[...document.querySelectorAll('button')].find(e=>/^(Neue Slicer-Dateien ansehen|View new slicer files|See new slicer files)/i.test((e.textContent||'').trim())); if(!b) return false; b.click(); return true; })()"""); assert ok
    await asyncio.sleep(2)
    return padded(await rect(p, DIALOG), 24)
PATCH["slicer-meldung"] = PATCH["einstellungen-slicer"] = PATCH["slicer-posteingang"] = {k: json.loads((HERE / FX).read_text())[k] for k in ("list_slicer_reports",)}

@scene("was-druckst-du")
async def m_wd(p):
    await asyncio.sleep(2.5)
    assert await btn(p, {"de": "Später einrichten", "en": "Set up later"}[LANG], exact=False); await asyncio.sleep(2.5)
    return padded(await rect(p, DIALOG), 24)
SPECIAL["was-druckst-du"] = {"3mf-katalog-setup-seen": ""}
PATCH["was-druckst-du"] = {"get_print_technology": {"value": "both", "asked": False}}

@scene("nur-ansehen")
async def m_view(p):
    await asyncio.sleep(3.5)
    return padded(await rect(p, DIALOG), 24)
PATCH["nur-ansehen"] = {"take_open_requests": [{"kind": "external", "sourceId": "ext1", "name": {"de": "Zahnrad 24 Zähne.stl", "en": "Gear 24 Teeth.stl"}[LANG], "sizeBytes": 96000, "extension": "stl"}]}

@scene("als-stl-speichern")
async def m_stl(p):
    await overview(p); await card_click(p, BOARD, dbl=True); await asyncio.sleep(3)
    ok = await p.js("""(() => { const b=[...document.querySelectorAll('button')].find(e=>/^(Als STL speichern|Save as STL)/.test((e.textContent||'').trim())); if(!b) return false; b.scrollIntoView({block:'center'}); b.click(); return true; })()"""); assert ok
    await asyncio.sleep(2)
    return padded(await rect(p, DIALOG), 24)

async def pm_select(p, name):
    await nav(p, T["pm"]); await asyncio.sleep(1)
    ok = await p.js(f"""(() => {{ const b=[...document.querySelectorAll('button,[role=button],div[tabindex]')].find(e=>(e.innerText||'').includes({json.dumps(name)}) && e.getBoundingClientRect().x<400 && e.getBoundingClientRect().width>150); if(!b) return false; b.click(); return true; }})()""")
    assert ok, name
    await asyncio.sleep(1.5)

@scene("ams-3h")
async def m_ams(p): await pm_select(p, "H3C")

@scene("druckstatistik")
async def m_stat(p):
    await pm_select(p, "Sovol")
    f = sect_js({"de": r"^Statistik", "en": r"^Statistics"}[LANG])
    await scroll_to(p, f, 60)
    r = await rect(p, f); print("stat", r)
    return padded(r, 14)

@scene("druckfehler-grund")
async def m_fail(p):
    await nav(p, T["mm"]); await asyncio.sleep(2)
    assert await btn(p, {"de": "Prüfen", "en": "Review"}[LANG]); await asyncio.sleep(2)
    sel = await p.js("""(() => { const ss=[...document.querySelectorAll('[role=dialog] select')]; const set=Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set;
      [['adhesion'],['other']].forEach(([v],i)=>{ if(ss[i]){ set.call(ss[i], v); ss[i].dispatchEvent(new Event('change',{bubbles:true})); } }); return ss.length; })()""")
    await asyncio.sleep(1)
    await p.js("""(() => { const t=document.querySelector('[role=dialog] textarea, [role=dialog] input:not([type=checkbox]):not([type=radio])'); if(!t) return; const set=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(t),'value').set; set.call(t, %s); t.dispatchEvent(new Event('input',{bubbles:true})); })()""" % json.dumps({"de": "Düse war beim Start zu kalt", "en": "Nozzle was too cold at the start"}[LANG]))
    await p.js("document.activeElement&&document.activeElement.blur&&document.activeElement.blur()"); await asyncio.sleep(0.8)
    return padded(await rect(p, DIALOG), 24)

@scene("thingiverse-suche")
async def m_thing(p):
    await settle(p, 3); await nav(p, "Thingiverse"); await asyncio.sleep(1.5)
    await p.js("""(() => { const i=document.querySelector('input[type=search],input[type=text]'); const s=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set; s.call(i, %s); i.dispatchEvent(new Event('input',{bubbles:true})); i.form && i.form.requestSubmit(); i.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true})); })()""" % json.dumps({"de": "Ordnung", "en": "organizer"}[LANG]))
    await asyncio.sleep(3)

@scene("update-hinweis")
async def s_upd(p):
    await asyncio.sleep(2)
    return padded(await rect(p, DIALOG), 24)
PATCH["update-hinweis"] = {"get_upgrade_notice": json.loads((HERE / FX).read_text())["get_upgrade_notice"]}


# ======================= 0.20.0 =======================
SET_SIZE = (1760, 1300)
S20 = {"de": dict(trash="Papierkorb", list_="Liste", folder="Ordner", creator="Ersteller", save_creator="Ersteller speichern"),
       "en": dict(trash="Trash", list_="List", folder="Folder", creator="Creator", save_creator="Save creator")}[LANG]
DLG = "(document.querySelector('[role=dialog][aria-label]')||document.querySelector('[role=dialog]'))"

WIN_SIZE = (1100, 1200)
WIN_URL = "http://localhost:1520/?window=settings"
SETTING_IDS = {"theme": "dark", "density": "compact", "display": "thumbnail", "viewerColor": "file", "language": LANG, "detail": "auto", "shortcuts": True, "view": "grid",
               "sort": "name", "direction": "asc", "bundles": True, "subfolders": True, "printMethod": "both", "importRename": True, "sourceCheck": False, "syncStart": True,
               "syncAdd": False, "autoTags": True, "dragOut": False, "close": "exit", "reports": False, "thingiverse": True, "channel": "stable", "verbose": False, "linuxMenu": False}
async def win_page(name):
    p = await page(SPECIAL.get(name), fixture=FIXT.get(name), patch={**DEFAULT_PATCH, **PATCH.get(name, {})}, size=WIN_SIZE, url=WIN_URL)
    return p
async def win_open(p, item):
    await asyncio.sleep(3)
    await p.js("""window.__demoEmit('settings-main-state', {modelCount:26, folderCount:6, cleanupScanning:false, cleanupError:null, sort:'name', sortDirection:'asc', importActive:false,
        reread:{state:'idle'}, update:{currentVersion:'0.20.0', info:null, phase:'idle', progress:null, error:null, notesError:null, dismissed:false, preview:false}, baseline:%s})""" % json.dumps(list(SETTING_IDS.items())))
    await asyncio.sleep(1)
    ok = await p.js("""(() => { const b=document.querySelector('[data-settings-nav-item="%s"]'); if(!b) return false; b.click(); return true; })()""" % item)
    assert ok, item
    await asyncio.sleep(1.5)
    await p.js('document.activeElement && document.activeElement.blur && document.activeElement.blur()')
    await p.send('Input.dispatchMouseEvent', type='mouseMoved', x=1090, y=1190)
    await asyncio.sleep(0.5)

async def run_win(name, item, after=None):
    p = await win_page(name)
    try:
        await win_open(p, item)
        crop = None
        if after: crop = (await after(p))["crop"]
        print(name, "console:", [c[:160] for c in p.console if c.startswith("error")][:3], "unknown:", await unknown(p))
        await save(p, name + '.png', crop=crop or [0, 0, WIN_SIZE[0], WIN_SIZE[1]])
    finally:
        await close_page(p)

async def main_win():
    for name, item in (("einstellungen-allgemein", "appearance"), ("einstellungen-katalog", "storage"), ("einstellungen-slicer", "slicers"),
                       ("einstellungen-wartung", "check"), ("einstellungen-info", "version")):
        if ONLY and name not in ONLY: continue
        await run_win(name, item)
    if not ONLY or "fenster-schliessen" in ONLY:
        async def after(p):
            await p.js("document.querySelectorAll('details').forEach(x=>{x.open=true;})"); await asyncio.sleep(1)
            r = await rect(p, "document.getElementById('settings-sec-program').parentElement")
            print("sec", r, await p.js("document.getElementById('settings-sec-program').parentElement.parentElement.getBoundingClientRect().height"))
            return padded(r, 14)
        await run_win("fenster-schliessen", "program", after)

@scene("modell-detailseite")
async def m_detail20(p):
    await overview(p); await card_click(p, {"de": "Rakete", "en": "Rocket"}[LANG], dbl=True); await asyncio.sleep(3)
    ok = await p.js("""(() => { const i=[...document.querySelectorAll('input')].find(e=>/Kleine Werkstatt/.test(e.value)); return !!i; })()""")
    print("creator field", ok)

@scene("katalog-liste")
async def m_list20(p):
    await overview(p); await seg(p, S20["list_"]); await asyncio.sleep(2)
    # ein Abschnitt teilweise markiert
    await p.js("""(() => { const els=[...document.querySelectorAll('[data-model-id]')]; const b=els[1] && els[1].querySelector('input[type=checkbox]'); if(b) b.click(); })()""")
    await asyncio.sleep(1)

@scene("filter-sortierung")
async def m_filter20(p):
    from PIL import Image
    await overview(p); await asyncio.sleep(1)
    ok = await p.js("""(() => { const b=document.querySelector('button[aria-label="%s"], [aria-label="%s"]'); if(!b) return false; b.click(); return true; })()""" % (S20["creator"], S20["creator"]))
    print("creator btn", ok); await asyncio.sleep(1)
    ok = await menuitem_any(p, {"de": "Kleine Werkstatt", "en": "Little Workshop"}[LANG]); print("creator opt", ok); await asyncio.sleep(1.5)
    await p.js('document.activeElement && document.activeElement.blur && document.activeElement.blur()')
    raw1 = OUT / ".f1.png"; await p.shot(raw1)
    ok = await p.js("""(() => { const b=[...document.querySelectorAll('button')].find(e=>/^(Name|Importdatum|Import date|Dateigröße|File size)/.test((e.textContent||'').trim()) && e.getBoundingClientRect().y<80 && e.getBoundingClientRect().x<700); if(!b) return false; b.click(); return true; })()""")
    assert ok; await asyncio.sleep(1)
    raw2 = OUT / ".f2.png"; await p.shot(raw2)
    k = cdp.DPR
    W = int(1500 * k)
    a = Image.open(raw1).convert("RGB").crop((0, 0, W, int(136 * k)))
    b = Image.open(raw2).convert("RGB").crop((0, 0, W, int(560 * k)))
    out = Image.new("RGB", (W, a.height + 16 + b.height), (255, 255, 255)); out.paste(a, (0, 0)); out.paste(b, (0, a.height + 16))
    out.save(OUT / "filter-sortierung.png", optimize=True); raw1.unlink(); raw2.unlink()
    print("->", OUT / "filter-sortierung.png")
    return {"skip": True}

@scene("papierkorb")
async def m_trash20(p):
    await settle(p, 3); await nav(p, S20["trash"]); await asyncio.sleep(2)
    await card_click(p, {"de": "Sechskantmutter", "en": "Hex Nut"}[LANG]); await asyncio.sleep(2)

for _k in ("einstellungen-allgemein","einstellungen-katalog","einstellungen-slicer","einstellungen-wartung","einstellungen-info","fenster-schliessen"): SCENES.pop(_k, None)

async def main():
    await main_win()
    for name, fn in SCENES.items():
        if ONLY and name not in ONLY: continue
        p = await page(SPECIAL.get(name), fixture=FIXT.get(name), patch={**DEFAULT_PATCH, **PATCH.get(name, {})}, size=SIZE.get(name, (cdp.W, cdp.H)))
        try:
            await asyncio.sleep(1.0)
            r = await fn(p)
            await p.send('Input.dispatchMouseEvent', type='mouseMoved', x=170, y=1068)
            await asyncio.sleep(0.6)
            print(name, "console:", [c[:200] for c in p.console if c.startswith("error")][:3], "unknown:", await unknown(p))
            if not (r and r.get('skip')): await save(p, name + '.png', **(r or {}))
        except Exception as ex:
            print('!!', name, repr(ex))
        finally:
            await close_page(p)

if __name__ == "__main__":
    asyncio.run(main())
