import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { DRIVER_PORT, startDriver, stopDriver, waitForAppGone } from './lib/driver.js';
import { appUnderTest, isolatedEnv, OUT_DIR } from './lib/run-env.js';
import { ensureTemplate, seedScratch, type Scratch } from './lib/seed.js';

let current: Scratch | null = null;

const labelOf = (specs: string[] | undefined) => (specs?.[0] ?? 'spec').split(/[\\/]/).pop()!.replace(/\.e2e\.ts$/, '');

/**
 * Copies the app's own log next to the screenshots, it explains most failures. Linux logs next to the data; on Windows
 * the log plugin writes below %LOCALAPPDATA%. Never throws: a failed copy must not fail the session on top of the test.
 */
function saveAppLog(label: string, appDataDir: string) {
  try {
    const identifier = basename(appDataDir);
    const candidates = [join(appDataDir, 'logs'), ...(process.env.LOCALAPPDATA ? [join(process.env.LOCALAPPDATA, identifier, 'logs')] : [])];
    const logs = candidates.find((dir) => existsSync(dir));
    if (logs) cpSync(logs, join(OUT_DIR, 'app-logs', label), { recursive: true });
    else writeFileSync(join(OUT_DIR, `${label}.nolog`), '');
  } catch (error) {
    console.log(`[e2e] could not save the app log of ${label}: ${error instanceof Error ? error.message : String(error)}`);
  }
}

export const config: WebdriverIO.Config = {
  runner: 'local',
  specs: ['./specs/**/*.e2e.ts'],
  maxInstances: 1, // one app at a time: the release build allows a single instance
  hostname: '127.0.0.1',
  port: DRIVER_PORT,
  path: '/',
  logLevel: 'warn',
  capabilities: [{
    browserName: 'wry',
    // tauri-driver does not speak WebDriver BiDi.
    'wdio:enforceWebDriverClassic': true,
    'tauri:options': { application: process.env.MFK_E2E_APP ?? '' },
  } as WebdriverIO.Capabilities],
  framework: 'mocha',
  reporters: ['spec'],
  mochaOpts: { ui: 'bdd', timeout: 120_000 },
  waitforTimeout: process.platform === 'win32' ? 30_000 : 15_000,

  async onPrepare() {
    mkdirSync(OUT_DIR, { recursive: true });
    appUnderTest();
    await ensureTemplate();
  },

  async beforeSession(_config, _caps, specs) {
    const label = labelOf(specs);
    await waitForAppGone(appUnderTest());
    current = seedScratch(label);
    // Marker for onComplete: afterSession is not reached when the session never started or deleteSession fails.
    try { writeFileSync(join(OUT_DIR, `scratch-${label}.json`), JSON.stringify({ label, appDataDir: current.appDataDir })); } catch { /* best effort */ }
    process.env.MFK_E2E_HOME = current.home;
    process.env.MFK_E2E_CATALOG = current.catalogDir;
    process.env.MFK_E2E_EXTRAS = current.extrasDir;
    await startDriver(isolatedEnv(current.home));
  },

  async afterTest(test, _context, { passed }) {
    if (passed) return;
    mkdirSync(join(OUT_DIR, 'screenshots'), { recursive: true });
    const name = `${test.parent} ${test.title}`.replace(/[^\w.-]+/g, '_').slice(0, 120);
    try { await browser.saveScreenshot(join(OUT_DIR, 'screenshots', `${name}.png`)); } catch { /* window may be gone */ }
  },

  // Runs before the session is deleted; a dead driver cannot take the log with it.
  async after(_result, _caps, specs) {
    if (current) saveAppLog(labelOf(specs), current.appDataDir);
  },

  async afterSession(_config, _caps, specs) {
    try { await stopDriver(); } catch (error) { console.log(`[e2e] stopDriver failed: ${error instanceof Error ? error.message : String(error)}`); }
    if (current) saveAppLog(labelOf(specs), current.appDataDir);
    try { await waitForAppGone(appUnderTest()); } catch (error) { console.log(`[e2e] waitForAppGone failed: ${error instanceof Error ? error.message : String(error)}`); }
  },

  // Launcher process, runs once at the end: catches sessions where neither after nor afterSession ran
  // ("Failed launching test session", or deleteSession throwing on a dead driver).
  onComplete() {
    try {
      for (const file of readdirSync(OUT_DIR).filter((f) => /^scratch-.+\.json$/.test(f))) {
        const { label, appDataDir } = JSON.parse(readFileSync(join(OUT_DIR, file), 'utf8')) as { label: string; appDataDir: string };
        if (!existsSync(join(OUT_DIR, 'app-logs', label)) && !existsSync(join(OUT_DIR, `${label}.nolog`))) saveAppLog(label, appDataDir);
      }
    } catch (error) {
      console.log(`[e2e] onComplete log rescue failed: ${error instanceof Error ? error.message : String(error)}`);
    }
  },
};
