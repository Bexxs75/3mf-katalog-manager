// Navigation and lookup helpers shared by the specs.
import { spawn, spawnSync } from 'node:child_process';
import { basename } from 'node:path';
import { driverStateLine } from './driver.js';
import { click, reveal, sleep, xpathLiteral } from './ui.js';

export const T = {
  appHeader: '3MF KATALOG',
  filesCount: (n: number) => `${n} Dateien`,
  helpLabel: 'Tastenkürzel und Tipps',
};

export async function waitForWindow() {
  // The window is shown only after the frontend reported ready; until then the
  // viewport is 0x0 and every geometry check would be meaningless.
  await browser.waitUntil(async () => (await browser.execute(() => window.innerWidth)) > 0, { timeout: 30000, timeoutMsg: 'window never got a size' });
}

export async function setViewport(width: number, height = 800) {
  await browser.setWindowRect(null, null, width, height);
  await browser.waitUntil(async () => (await browser.execute(() => window.innerWidth)) === width, { timeout: 10000, timeoutMsg: `viewport did not become ${width} px wide` });
}

/** Finished first-run state, so tests do not have to go through the setup dialog. */
export async function configureFrontend(catalogDir: string, pinnedDetails = false) {
  // Wait for IPC so the fixture is persisted before the reload mounts the catalog.
  await browser.waitUntil(async () => {
    try {
      await browser.execute(async (dir: string, pinned: boolean) => {
        const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke: (command: string, args: Record<string, unknown>) => Promise<unknown> } }).__TAURI_INTERNALS__;
        const values: Record<string, string> = {
          '3mf-katalog-base-dir': dir,
          '3mf-katalog-setup-seen': '1',
          '3mf-katalog-language': 'de',
          '3mf-katalog-theme': 'light',
          '3mf-katalog-dnd-tip-dismissed': 'true',
          // Keep the release notice out of catalog interaction tests.
          '3mf-katalog-last-seen-version': '999.0.0',
          '3mf-katalog-detail-panel': pinned ? 'pinned' : 'auto',
        };
        for (const [key, value] of Object.entries(values)) await ipc.invoke('set_ui_setting', { key, value });
      }, catalogDir, pinnedDetails);
      return true;
    } catch { return false; }
  }, { timeout: 60000, interval: 500, timeoutMsg: 'the frontend could not persist UI settings within 60 s' });
  await browser.refresh();
  await waitForWindow();
}

/** Starts from a configured, loaded catalog at the given width. */
export async function openCatalog(width = 1280, height = 800, options: { pinnedDetails?: boolean } = {}) {
  await waitForWindow();
  await configureFrontend(process.env.MFK_E2E_CATALOG!, options.pinnedDetails);
  await setViewport(width, height);
  await $('[data-model-id]').waitForExist({ timeout: 20000 });
}

export async function railTo(label: 'Katalog' | 'Material Manager' | 'Printer Manager' | 'Papierkorb') {
  await click($(`[aria-label="${label}"]`));
}

/** Clicks a rail entry and waits for its view; a click swallowed while the app settles is repeated (a repeat on the active entry is harmless). */
export async function railToAndWait(label: Parameters<typeof railTo>[0], ready: () => Promise<boolean>) {
  for (let attempt = 0; attempt < 3; attempt++) {
    await railTo(label);
    try {
      await browser.waitUntil(async () => { try { return await ready(); } catch { return false; } }, { timeout: 8000, interval: 250 });
      return;
    } catch { /* view did not appear, click again */ }
  }
  throw new Error(`the view "${label}" did not appear`);
}

// The settings list on the left names every section; a group (the former tab) opens on its first section.
const SETTINGS_GROUP_FIRST = { 'Allgemein': 'appearance', 'Katalog': 'storage', 'Slicer & Dienste': 'handover', 'Wartung': 'check', 'Info': 'version' } as const;

async function settingsItem(id: string) {
  const el = await $(`[data-settings-nav-item="${id}"]`);
  return (await el.isExisting()) ? el : null;
}

async function settingsItemAppears(id: string, timeout = 10000) {
  const el = await $(`[data-settings-nav-item="${id}"]`);
  await el.waitForExist({ timeout, timeoutMsg: `no settings entry "${id}"` });
  return el;
}

// The desktop app opens the settings in a window of their own (a second WebDriver handle); only when that fails the
// panel lies over the main window. These helpers serve both: they notice the new handle, switch to it, and
// switch back to the main window when the settings are closed.
let mainHandle: string | undefined;

/** The driver reports a window that vanished (e.g. the settings window closing itself) as "no such window". */
function isNoSuchWindow(error: unknown): boolean {
  return /no such window/i.test(error instanceof Error ? `${error.name} ${error.message}` : String(error));
}

/** Handle list, or [] while the driver momentarily has no window to ask. */
async function handlesOrEmpty(): Promise<string[]> {
  try { return await browser.getWindowHandles(); } catch { return []; }
}

async function settingsWindowHandle(): Promise<string | undefined> {
  const handles = await handlesOrEmpty();
  return handles.find(handle => handle !== mainHandle);
}

/** Handle list, current handle and titles to the log, so the next CI run shows what the driver saw. */
async function logWindowState(context: string, error?: unknown) {
  // First and without any driver command, so it is logged even when the driver hangs in the calls below.
  const state = await driverStateLine();
  if (state) console.log(`[e2e settings] ${new Date().toISOString()} ${context}: ${state}`);
  const handles = await handlesOrEmpty();
  let current = '(unreadable)';
  try { current = await browser.getWindowHandle(); } catch { /* no current window */ }
  const titles: string[] = [];
  for (const handle of handles) {
    try { await browser.switchToWindow(handle); titles.push(`${handle}="${await browser.getTitle()}"`); } catch { titles.push(`${handle}=(unreadable)`); }
  }
  try { if (current !== '(unreadable)' && handles.includes(current)) await browser.switchToWindow(current); } catch { /* ignore */ }
  console.log(`[e2e settings] ${new Date().toISOString()} ${context}: handles=[${handles.join(', ')}] main=${mainHandle ?? '-'} current=${current} titles=[${titles.join('; ')}]${error ? ` error=${error instanceof Error ? error.message : String(error)}` : ''}`);
}

/**
 * Brings the driver back to the main window, whatever state the settings window is in. The handle list may be empty
 * or stale for a moment after a window closed, so wait (bounded) until the main window shows up in it.
 * Without a known main window, the first window the driver can see becomes it.
 */
export async function ensureMainWindow() {
  let lastError: unknown;
  try {
    await browser.waitUntil(async () => {
      const handles = await handlesOrEmpty();
      if (mainHandle === undefined) {
        let current: string | undefined;
        try { current = await browser.getWindowHandle(); } catch { current = handles[0]; }
        if (current === undefined) return false;
        mainHandle = current;
      }
      if (!handles.includes(mainHandle)) return false;
      try { await browser.switchToWindow(mainHandle); return true; } catch (error) { lastError = error; return false; }
    }, { timeout: 15000, interval: 250 });
  } catch {
    await logWindowState('ensureMainWindow failed', lastError);
    throw new Error(`the main window ${mainHandle ?? '(unknown)'} is gone; no window to return to`);
  }
}

/** True while the driver is in the settings window (not in the main window). */
async function inSettingsWindow(): Promise<boolean> {
  if (mainHandle === undefined) return false;
  try {
    return (await browser.getWindowHandle()) !== mainHandle;
  } catch (error) {
    if (!isNoSuchWindow(error)) throw error;
    // The window we were in is gone: that is the main window only if it is still listed; recover onto it.
    await ensureMainWindow();
    return false;
  }
}

/**
 * The settings window is created hidden and shown once its page has painted (or by the backend's reserve after 3 s).
 * Its DOM exists before that, but pointer input into the hidden window fails with "move target out of bounds",
 * so wait until the window the driver is in is actually shown.
 */
async function waitUntilShown() {
  await browser.waitUntil(async () => {
    try {
      return await browser.execute(() => document.visibilityState === 'visible' && window.innerWidth > 0 && window.innerHeight > 0);
    } catch { return false; }
  }, { timeout: 15000, interval: 200, timeoutMsg: 'the settings window was never shown' });
}

/**
 * Windows only: the backend shows the still hidden settings window itself after SHOW_RESERVE_MS = 3000, counted from the
 * end of build() (src-tauri/src/settings_window.rs, "the page did not report ready"). Switching into the window while
 * that replacement show() is due made the driver answer "no such window" or drop the connection (os error 10054), and
 * "Fertig" could be clicked before show() came. So wait until the window is visible natively (no driver command);
 * this time counted from the click is only the fallback when the native check does not work.
 */
const SETTINGS_SHOW_SETTLE_MS = 3500;
// Covers the slowest click-to-show seen on the runner with margin: in run 50851087032 the check gave up after 8 s and
// the backend's reserve show() came 1.6 s later, while the fallback below had long let driver commands into the still
// hidden window; msedgedriver died 0.11 s after that show() (#199).
const SETTINGS_SHOWN_WAIT_MS = 20000;
const SETTINGS_SHOWN_SETTLE_MS = 500;
// The window title follows the app language (settingsTitle in src/i18n/*.ts); the main window title never equals one of these.
const SETTINGS_TITLES = ['Einstellungen', 'Settings', 'Ajustes', 'Paramètres'];
let settingsOpenCount = 0;

/**
 * Windows only: polls (in one PowerShell process, every 200 ms) until the app process has a visible top-level window
 * titled like the settings window. true = seen, false = not within the time, null = the check itself did not work.
 */
async function waitForSettingsWindowShown(): Promise<boolean | null> {
  const processName = basename(process.env.MFK_E2E_APP ?? 'mf-katalog-manager.exe').replace(/\.exe$/i, '');
  const script = `
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class MfkWindows {
  delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr lParam);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int max);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  public static string[] VisibleTitles(uint[] pids) {
    var found = new List<string>();
    var wanted = new List<uint>(pids);
    EnumWindows((hWnd, lParam) => {
      uint pid;
      GetWindowThreadProcessId(hWnd, out pid);
      if (wanted.Contains(pid) && IsWindowVisible(hWnd)) {
        var text = new StringBuilder(256);
        GetWindowText(hWnd, text, text.Capacity);
        found.Add(text.ToString());
      }
      return true;
    }, IntPtr.Zero);
    return found.ToArray();
  }
}
'@
$titles = @(${SETTINGS_TITLES.map((title) => `'${title}'`).join(', ')})
$deadline = (Get-Date).AddMilliseconds(${SETTINGS_SHOWN_WAIT_MS})
while ((Get-Date) -lt $deadline) {
  $ids = @(Get-Process -Name '${processName}' -ErrorAction SilentlyContinue | ForEach-Object { [uint32]$_.Id })
  if ($ids.Count -gt 0) {
    foreach ($title in [MfkWindows]::VisibleTitles([uint32[]]$ids)) { if ($titles -contains $title) { exit 0 } }
  }
  Start-Sleep -Milliseconds 200
}
exit 3`;
  const encoded = Buffer.from(script, 'utf16le').toString('base64');
  return new Promise((resolve) => {
    let settled = false;
    const finish = (value: boolean | null) => { if (!settled) { settled = true; resolve(value); } };
    try {
      const child = spawn('powershell', ['-NoProfile', '-NonInteractive', '-EncodedCommand', encoded], { stdio: 'ignore', windowsHide: true });
      const timer = setTimeout(() => { child.kill(); finish(null); }, SETTINGS_SHOWN_WAIT_MS + 15000);
      child.once('error', () => { clearTimeout(timer); finish(null); });
      child.once('exit', (code) => { clearTimeout(timer); finish(code === 0 ? true : code === 3 ? false : null); });
    } catch { finish(null); }
  });
}

async function openSettingsOnce(target?: keyof typeof SETTINGS_GROUP_FIRST | { section: string }) {
  // The handle of the main window is the one we are in when nothing of the settings is open yet.
  if (mainHandle === undefined || !(await handlesOrEmpty()).includes(mainHandle)) mainHandle = await browser.getWindowHandle();
  const probe = typeof target === 'object' ? target.section : SETTINGS_GROUP_FIRST[target ?? 'Allgemein'];
  // A click right after startup is sometimes swallowed while the app still settles (slow CI runners):
  // open again when nothing appeared, never click while it is already open (that would close the overlay).
  for (let attempt = 0; attempt < 3; attempt++) {
    if (await inSettingsWindow() || await settingsItem(probe)) break;
    // The panel itself is also labelled "Einstellungen"; only the rail button toggles it.
    const clickedAt = Date.now();
    await click(await $('button[aria-label="Einstellungen"]'));
    // Before any driver command: a command in flight while the backend calls show() can kill the driver connection.
    const shown = process.platform === 'win32' ? await waitForSettingsWindowShown() : null;
    const visibleAfterMs = Date.now() - clickedAt;
    try {
      await browser.waitUntil(async () => !!(await settingsItem(probe)) || !!(await settingsWindowHandle()), { timeout: 6000, interval: 200 });
      const handle = await settingsWindowHandle();
      if (handle) {
        if (shown === true) await sleep(SETTINGS_SHOWN_SETTLE_MS);
        else if (process.platform === 'win32') await sleep(Math.max(0, clickedAt + SETTINGS_SHOW_SETTLE_MS - Date.now()));
        // Every open, before the driver enters the new window: if the driver dies, this tells whether it was already gone
        // before the first command in the settings window (#199). Process list only, no driver command.
        if (process.platform === 'win32') {
          const native = shown === true ? `visible after ${visibleAfterMs} ms` : shown === false ? `not visible within ${SETTINGS_SHOWN_WAIT_MS} ms` : 'native check did not work';
          console.log(`[e2e settings] ${new Date().toISOString()} open #${++settingsOpenCount} attempt ${attempt + 1}: ${native}; before switching ${Date.now() - clickedAt} ms after the click; ${await driverStateLine()}`);
        }
        await browser.switchToWindow(handle);
      }
      await settingsItemAppears(probe, 6000);
      break;
    } catch (error) {
      await logWindowState(`openSettings attempt ${attempt + 1} did not show "${probe}"`, error);
      /* try the click again */
    }
  }
  if (await inSettingsWindow()) await waitUntilShown();
  if (target) await click(await settingsItemAppears(probe));
}

/**
 * Opens the settings and optionally selects a section: a group name (its first section) or `{ section }` for an exact
 * section id such as `help`. Afterwards the driver is in the window that shows them. If the window vanishes
 * underneath the driver ("no such window"), the driver returns to the main window and the opening is repeated once.
 */
export async function openSettings(target?: keyof typeof SETTINGS_GROUP_FIRST | { section: string }) {
  try {
    await openSettingsOnce(target);
  } catch (error) {
    if (!isNoSuchWindow(error)) { await logWindowState('openSettings failed', error); throw error; }
    await logWindowState('openSettings lost its window, retrying once', error);
    await ensureMainWindow();
    try {
      await openSettingsOnce(target);
    } catch (retryError) {
      await logWindowState('openSettings failed after retry', retryError);
      throw retryError;
    }
  }
}

export async function closeSettings() {
  if (await inSettingsWindow()) {
    const settingsHandle = await browser.getWindowHandle().catch(() => undefined);
    try {
      // The native window ends with "Fertig"; after a changed size it first asks about it: Escape leaves everything as it is.
      // The window closes on the press, so the driver may no longer find it when it releases the button ("no such window"
      // on the actions call); that is the expected end here. Any other error stays an error.
      try {
        await click(await $('button=Fertig'));
      } catch (error) {
        if (!isNoSuchWindow(error)) throw error;
      }
      await browser.waitUntil(async () => {
        const handles = await handlesOrEmpty();
        if (settingsHandle ? !handles.includes(settingsHandle) : handles.length < 2) return true;
        try { if (await $('[role="alertdialog"]').isExisting()) await browser.keys(['Escape']); } catch { /* the window just went */ }
        return false;
      }, { timeout: 15000, interval: 300, timeoutMsg: 'the settings window did not close' });
    } catch (error) {
      await logWindowState('closeSettings failed', error);
      throw error;
    }
    await ensureMainWindow();
    return;
  }
  const close = await $('[aria-label="Einstellungen schließen"]');
  if (await close.isExisting()) await click(close);
}

export async function cardByName(name: string) {
  const card = await $(`//div[@data-model-id][.//div[@data-card-metadata]/div[normalize-space()=${xpathLiteral(name)}]]`);
  await card.waitForExist({ timeout: 10000, timeoutMsg: `no card named ${name}` });
  return card;
}

/** Sidebar row (folder, collection) by its visible name. */
export async function sidebarRow(name: string) {
  const lit = xpathLiteral(name);
  const row = await $(`//aside//*[self::button or (self::div and @role="button")][.//span[normalize-space()=${lit}]] | //aside//*[self::div or self::button][normalize-space(text())=${lit}]`);
  await row.waitForExist({ timeout: 10000, timeoutMsg: `no sidebar entry ${name}` });
  return row;
}

export async function expandCatalogRoot() {
  const root = await sidebarRow('Katalog');
  const chevron = await root.$('span');
  await reveal(chevron);
  await click(chevron);
  await sidebarRow('Deko');
}

/** Titles of the native top-level windows (Linux only; WebDriver cannot read them). */
export function nativeWindowTitles(): string[] {
  const out = spawnSync('xwininfo', ['-root', '-tree'], { encoding: 'utf8' }).stdout ?? '';
  return out.split('\n').map((l) => /"([^"]+)"/.exec(l)?.[1]).filter((t): t is string => !!t);
}

export { sleep };

/** A timeout remains a failure; only the app's explicit WebGL fallback allows a skip. */
export async function waitForPlateViewer(): Promise<boolean> {
  const bar = () => $('[data-plate-selector]');
  const unsupported = () => $('//*[@data-detail-viewer]//h3[normalize-space()="Die 3D-Ansicht wird auf diesem Rechner nicht unterstützt"]');
  await browser.waitUntil(async () => await bar().isDisplayed() || await unsupported().isDisplayed(), {
    timeout: 20000, timeoutMsg: 'Neither plate controls nor an explicit WebGL-unavailable message appeared',
  });
  return await bar().isDisplayed();
}
