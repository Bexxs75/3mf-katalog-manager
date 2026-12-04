// Builds the starting state of every test file: a catalog database plus real
// model files in a throw-away home. The database comes from the app itself
// (a template created by launching it once), so the schema is never
// duplicated here and cannot drift from the app's migrations.
import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { basename, dirname, join } from 'node:path';
import { buildFixtures, CATALOG, stripedPng } from '../fixtures/make-fixtures.mjs';
import { appStateDirs, appUnderTest, assertDisposableWindowsProfile, dataRoot, findAppDataDir, IS_WINDOWS, isolatedEnv, makeScratchDir, OUT_DIR } from './run-env.js';

export interface Scratch {
  home: string;
  catalogDir: string;
  extrasDir: string;
  appDataDir: string;
}

const TEMPLATE = join(OUT_DIR, 'template', 'catalog.db');
// Folder name the app uses below the data root (its bundle identifier); differs between preview and debug builds.
const TEMPLATE_ID = join(OUT_DIR, 'template', 'identifier.txt');

/** Removes a folder; on Windows the web view processes of a just-closed app keep files locked for a moment. */
function removeDir(path: string) {
  rmSync(path, { recursive: true, force: true, maxRetries: 20, retryDelay: 500 });
}

/** Ends the app with all its child processes (the web view); child.kill() leaves those running on Windows. */
function killTree(child: ChildProcess) {
  if (IS_WINDOWS && child.pid) spawnSync('taskkill', ['/F', '/T', '/PID', String(child.pid)], { stdio: 'ignore' });
  else child.kill('SIGTERM');
}

async function sleep(ms: number) { await new Promise((r) => setTimeout(r, ms)); }

/**
 * Schema version of a migrated catalog, or a reason why it is not readable (yet). The app runs every migration step in
 * a transaction of its own, so a read can fail for a moment while a step holds the write lock, and an early step can
 * already show a version above 0 while later steps are still to come.
 */
function schemaState(dbPath: string): { version: number } | { problem: string } {
  try {
    const db = new DatabaseSync(dbPath, { readOnly: true });
    try {
      const v = (db.prepare('PRAGMA user_version').get() as { user_version: number }).user_version;
      const has = db.prepare("SELECT 1 AS x FROM sqlite_master WHERE name = 'printer_jobs'").get();
      if (v > 0 && has) return { version: v };
      return { problem: `schema not ready (user_version ${v}, printer_jobs ${has ? 'present' : 'missing'})` };
    } finally { db.close(); }
  } catch (e) { return { problem: `not readable: ${(e as Error).message}` }; }
}

/** How long the schema version has to stay the same before the migrations count as finished. */
const SCHEMA_STABLE_MS = 2000;

/** Waits until a launched app process has exited (single-instance lock released). */
export async function waitForExit(child: ChildProcess, ms = 15000) {
  if (child.exitCode !== null || child.signalCode !== null) return;
  await Promise.race([new Promise((r) => child.once('exit', r)), sleep(ms)]);
  if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
}

/**
 * Launches the app once in an empty home so it creates and migrates its own
 * database, then stores that file as the template for all later seeds.
 */
export async function ensureTemplate(): Promise<void> {
  assertDisposableWindowsProfile();
  if (existsSync(TEMPLATE)) rmSync(TEMPLATE);
  const home = makeScratchDir('template');
  const child = spawn(appUnderTest(), [], { env: { ...process.env, ...isolatedEnv(home) }, stdio: ['ignore', 'pipe', 'pipe'] });
  // Without the app's own output a failed start (missing DLL, crash) is invisible on CI.
  let output = '';
  child.stdout?.on('data', (d) => { output += d; });
  child.stderr?.on('data', (d) => { output += d; });
  child.on('error', (e) => { output += `spawn error: ${e.message}\n`; });
  try {
    // The first start on a Windows runner (web view, antivirus scan) can take well over a minute.
    const startupMs = IS_WINDOWS ? 180000 : 60000;
    const started = Date.now();
    const deadline = started + startupMs;
    let dir: string | null = null;
    // Decided once per poll and remembered: asking again after the loop could hit the next migration step's write
    // lock and report "not ready" for a catalog that was just found ready (seen on a Windows runner after ~5 s).
    let ready = false;
    let lastProblem = 'no catalog folder yet';
    let stableVersion = 0, stableSince = 0;
    while (Date.now() < deadline) {
      dir = findAppDataDir(home);
      if (dir) {
        const state = schemaState(join(dir, 'catalog.db'));
        if ('version' in state) {
          if (stableVersion !== state.version) { stableVersion = state.version; stableSince = Date.now(); }
          if (Date.now() - stableSince >= SCHEMA_STABLE_MS) { ready = true; break; }
        } else {
          // A failed read alone does not reset the clock: it only means a write was going on at that moment.
          lastProblem = state.problem;
        }
      }
      await sleep(500);
    }
    if (!dir || !ready) {
      const roots = [dataRoot(home), ...(IS_WINDOWS ? [process.env.LOCALAPPDATA ?? ''] : [])].filter(Boolean);
      const listing = roots.map((r) => {
        if (!existsSync(r)) return `${r}: (missing)`;
        const ours = readdirSync(r).filter((e) => /mfk|katalog/i.test(e));
        const inside = ours.map((e) => `${e}[${readdirSync(join(r, e)).join(', ')}]`);
        return `${r}: ${inside.join('; ') || '(no entry of ours)'}`;
      }).join('\n');
      const log = join(OUT_DIR, 'app-logs', 'template-launch.log');
      mkdirSync(dirname(log), { recursive: true });
      writeFileSync(log, output);
      const waited = Math.round((Date.now() - started) / 1000);
      throw new Error(`the app did not create its catalog database within ${waited} s (limit ${startupMs / 1000} s, last check: ${lastProblem}, last version seen ${stableVersion || 'none'}; exit ${child.exitCode ?? 'still running'}, signal ${child.signalCode ?? 'none'})\n${listing}\napp output (last 2000 chars):\n${output.slice(-2000)}`);
    }
    // Let the startup tasks (hash backfill etc.) finish before the copy.
    await sleep(1500);
  } finally {
    killTree(child);
    await waitForExit(child);
    if (IS_WINDOWS) await sleep(3000);
  }
  const dir = findAppDataDir(home)!;
  // Opening for writing also rolls back what a killed app may have left half written.
  const db = new DatabaseSync(join(dir, 'catalog.db'));
  db.exec('PRAGMA wal_checkpoint(TRUNCATE)');
  db.close();
  const after = schemaState(join(dir, 'catalog.db'));
  if (!('version' in after)) throw new Error(`the template catalog is not usable after the app was closed: ${after.problem}`);
  mkdirSync(dirname(TEMPLATE), { recursive: true });
  copyFileSync(join(dir, 'catalog.db'), TEMPLATE);
  writeFileSync(TEMPLATE_ID, basename(dir));
  // Windows shares the real profile, so leave nothing of the template run behind.
  for (const state of appStateDirs(home, basename(dir))) removeDir(state);
  removeDir(home);
}

/** Creates a fresh home with fixture files and a seeded database. */
export function seedScratch(label: string): Scratch {
  if (!existsSync(TEMPLATE)) throw new Error('template database missing: ensureTemplate() must run first');
  const home = makeScratchDir(label);
  const catalogDir = join(home, 'Katalog');
  const extrasDir = join(home, 'Extras');
  buildFixtures(catalogDir, extrasDir);

  const identifier = readFileSync(TEMPLATE_ID, 'utf8').trim();
  // On Windows the state lives in the real profile: start every file from nothing.
  for (const state of appStateDirs(home, identifier)) removeDir(state);
  const appDataDir = join(dataRoot(home), identifier);
  mkdirSync(appDataDir, { recursive: true });
  copyFileSync(TEMPLATE, join(appDataDir, 'catalog.db'));

  const db = new DatabaseSync(join(appDataDir, 'catalog.db'));
  try {
    db.exec('PRAGMA foreign_keys = ON');
    const insertFolder = db.prepare('INSERT INTO folders (name, path, parent_id) VALUES (?, ?, ?)');
    const root = Number(insertFolder.run(basename(catalogDir), catalogDir, null).lastInsertRowid);
    const folderIds = new Map<string, number>();
    for (const name of CATALOG.folders) folderIds.set(name, Number(insertFolder.run(name, join(catalogDir, name), root).lastInsertRowid));

    const insertFile = db.prepare(`INSERT INTO files
      (name, path, file_type, folder_id, file_size_bytes, dimension_x_mm, dimension_y_mm, dimension_z_mm,
       object_count, imported_at, file_modified_at, plate_count)
      VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, '2026-09-01T10:00:00Z', '2026-09-01T10:00:00Z', ?)`);
    for (const f of CATALOG.files) {
      const [folder, name] = f.path.split('/');
      const full = join(catalogDir, folder, name);
      const d = (f as { dims?: number[] }).dims ?? [null, null, null];
      insertFile.run(name, full, f.type, folderIds.get(folder)!, statSync(full).size, d[0], d[1], d[2], (f as { plates?: number }).plates ?? null);
    }

    // An embedded thumbnail makes the detail page offer the "Bild"/"3D-Ansicht" toggle for this model.
    db.prepare("UPDATE files SET thumbnail_png = ? WHERE name = 'Dreiplatten.3mf'").run(stripedPng());
    db.prepare("INSERT INTO app_settings (key, value) VALUES ('catalog_base_dir', ?)").run(catalogDir);
    // The "What do you print with?" notice would pop up over the test window and swallow clicks; the
    // test installation counts as one that has already answered it.
    db.prepare("INSERT INTO app_settings (key, value) VALUES ('print_technology_asked', '1')").run();
    db.prepare("INSERT INTO collections (name, created_at) VALUES ('Testsammlung', '2026-09-01T10:00:00Z')").run();
    db.prepare("INSERT INTO printers (name, kind, position) VALUES ('Testdrucker Alpha', 'filament', 0)").run();
    const spool = db.prepare(`INSERT INTO filament_spools
      (material, manufacturer, color, diameter_mm, original_weight_g, remaining_weight_g, created_at, color_hex, kind)
      VALUES (?, ?, ?, 1.75, 1000, ?, '2026-09-01T10:00:00Z', ?, 'filament')`);
    spool.run('PLA', 'Testhersteller', 'Orange', 800, '#FF8000');
    spool.run('PETG', 'Testhersteller', 'Blau', 450, '#2244CC');
  } finally { db.close(); }
  return { home, catalogDir, extrasDir, appDataDir };
}
