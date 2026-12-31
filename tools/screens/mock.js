// Replaces the Tauri bridge in the browser: read commands return the answers
// recorded with the real Rust code (tools/screens/fixtures), write commands are
// kept in memory or just acknowledged. Modelled on @tauri-apps/api/mocks
// (mockIPC + mockWindows). __FIXTURE__ and __PREFS__ are filled in by the runner.
(function () {
  const FX = __FIXTURE__;
  const PREFS = __PREFS__;
  try {
    for (const [k, v] of Object.entries(PREFS)) localStorage.setItem(k, v);
  } catch (e) {}

  // Fixed "now" (it keeps running): relative times such as "synced 5 days ago" must not depend on the day the pictures are taken.
  // 2026-10-03, the date of the log lines in the pictures: nothing counts as "new" (7 days), the sync times of the fixtures read "6 days ago".
  try {
    const OFFSET = 1791028800 * 1000 - Date.now();
    const RealDate = Date;
    class FixedDate extends RealDate {
      constructor(...args) { if (args.length === 0) super(RealDate.now() + OFFSET); else super(...args); }
      static now() { return RealDate.now() + OFFSET; }
    }
    window.Date = FixedDate;
  } catch (e) {}

  const clone = (v) => (v === undefined ? null : JSON.parse(JSON.stringify(v)));
  const b64ToBuf = (b64) => {
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out.buffer;
  };
  const snapshots = window.__demoSnapshots = Object.assign({}, __SNAPSHOTS__);
  // Fields that models got after the base catalogs were recorded.
  const newFields = { printInfo: null, printDataState: 'none', license: null, sourcePlatform: null, sourceModelId: null, sourceProfileId: null };
  const withSnapshots = (files) =>
    files.map((f) => ({ ...newFields, ...f, ...(snapshots[f.id] ? { renderSnapshotImage: snapshots[f.id] } : {}) }));
  window.__demoUnknown = [];

  // Preferences of the desktop app: get_ui_settings hands the app what the pictures were set up with.
  const version = FX.get_app_version;
  const uiValues = Object.assign({ '3mf-katalog-last-seen-version': '99.0.0' }, PREFS);  // no "what's new" dialog
  for (const [k, v] of Object.entries(uiValues)) if (v === '') delete uiValues[k];
  // Answers of commands that only need a quiet default. A fixture with the same key wins.
  const DEFAULTS = {
    'plugin:log|log': null,
    get_print_technology: { value: PREFS['3mf-katalog-filament-kind'] === 'resin' ? 'both' : 'both', answered: true },
    get_auto_tagging: true,
    get_import_rename_enabled: false,
    get_source_check_on_start: false,
    get_sync_on_start: false,
    get_sync_auto_add: false,
    get_drag_out_enabled: true,
    get_close_behavior: { action: 'quit', trayAvailable: true },
    get_linux_menu_status: null,
    get_slicer_report_setup: { enabled: false, programPath: null, pathChanged: false, commands: [] },
    get_thingiverse_settings: { enabled: false, hasToken: false, tokenMask: null, usageToday: 0, dailyLimit: 300 },
    get_update_channel: 'stable',
    get_verbose_logging: { enabled: false },
    get_upgrade_notice: null,
    set_tray_labels: null,
    settings_window_ready: null,
    splitter_ai_status: { enabled: false, connections: 0, bridgeDir: null, mcpProgram: null, modelOffered: false, remembered: false, previewMode: 'off', startError: null },
    splitter_ai_offer_model: null,
    splitter_ai_proposals: [],
    take_open_requests: [],
    is_preview_build: false,
    check_app_update: { currentVersion: version, availableVersion: null, releaseUrl: null, canInstall: true, lastUpdate: null, checkFailed: false },
    list_slicer_reports: [],
    run_start_sync: { ran: false, busy: false, newFiles: 0, renamed: 0, missingFiles: 0, missingFolders: 0, duplicates: 0, unreachableRoots: 0, applied: null },
    get_settings_window_prefs: { mode: 'never', width: null, height: null },
    set_settings_window_title: null,
    wait_for_settings_flush: null,
    list_image_packs: [],
    list_available_image_packs: [],
    get_addon_status: { available: true, state: 'installed', installedVersion: version, appVersion: version, sizeBytes: 41000000, installing: false },
    list_source_folders: [],
    list_source_dirs: [],
    list_bundles: [],
    list_file_collections: [],
    list_suggested_auto_tags: [],
    get_print_statistics: { rows: [], truncated: false, firstConnectedAt: null },
    get_data_paths: null,
    get_catalog_web_link: null,
    list_blocked_auto_tags: [],
    list_rejected_count: 0,
    count_known_copies: 0,
    list_known_copies: [],
    list_companions: [],
    has_step_preview: false,
    get_runtime_environment: { container: false },
    has_network_filesystem_warning: false,
    save_window_theme: null,
    frontend_ready: null,
    mark_file_viewed: null,
    register_existing_catalog_base_dir: null,
    save_main_window_state: null,
  };

  const callbacks = new Map();
  const listeners = new Map();
  function registerCallback(cb, once = false) {
    const id = window.crypto.getRandomValues(new Uint32Array(1))[0];
    callbacks.set(id, (data) => {
      if (once) callbacks.delete(id);
      return cb && cb(data);
    });
    return id;
  }

  window.__demoOver = {};
  async function invoke(cmd, args = {}) {
    if (Object.prototype.hasOwnProperty.call(window.__demoOver, cmd)) return clone(window.__demoOver[cmd]);
    if (cmd === 'scan_catalog_disk' && FX[cmd]) return clone({ renamedFiles: [], duplicateFiles: [], missingFolders: [], trashBlockedCount: 0, ...FX[cmd] });
    if (cmd === 'list_printer_history') {
      // older recordings call the printer's status "status", today it is "rawStatus"
      const rows = FX[cmd + ':' + args.printerId] || FX[cmd] || [];
      return clone(rows).map((r) => ({ ...r, rawStatus: r.rawStatus || r.status || 'completed' }));
    }
    const thing = args.thingId !== undefined && args.size ? args.thingId + ':' + args.size : args.thingId;
    const key = [args.fileId, args.companionId, args.printerId, args.sourceId, thing].find((k) => k !== undefined && k !== null);
    if (key !== undefined && Object.prototype.hasOwnProperty.call(FX, cmd + ':' + key)) return clone(FX[cmd + ':' + key]);
    switch (cmd) {
      case 'plugin:event|listen':
        if (!listeners.has(args.event)) listeners.set(args.event, []);
        listeners.get(args.event).push(args.handler);
        return args.handler;
      case 'plugin:event|unlisten':
      case 'plugin:event|emit':
        return null;
      case 'list_files':
        return withSnapshots(clone(FX.list_files));
      case 'list_file_summaries':
        return withSnapshots(clone(FX.list_file_summaries));
      case 'list_files_by_ids':
        return withSnapshots(clone(FX.list_files.filter((f) => (args.ids || []).includes(f.id))));
      case 'list_collection_files':
        return withSnapshots(clone(FX['list_collection_files:' + args.collectionId] || []));
      case 'list_print_log_entries':
        return clone(FX['list_print_log_entries:' + args.fileId] || []);
      case 'get_model_geometry':
        if (window.__demoFailGeometry) throw { message: 'not found', expected: true, code: 'notFound' };
        return b64ToBuf(FX.__geometry[args.fileId]);
      case 'set_render_snapshot':
        snapshots[args.fileId] = 'data:image/png;base64,' + args.imageBase64;
        return null;
      case 'preview_printer_job': {
        // what confirming would book: the grams of the print from the chosen spool
        const jobs = FX.list_open_printer_jobs || [];
        const line = (jobId, spoolId) => { const g = (jobs.find((j) => j.id === jobId) || {}).grams ?? 0; return { spoolId, grams: g, materialMismatch: false, deductions: [{ spoolId, grams: g }], missingG: 0 }; };
        return (args.decisions || []).map((d) => (d.slotSpoolIds || [d.spoolId]).map((sp) => line(d.jobId, sp)));
      }
      case 'move_files_to_folder':
        return (args.fileIds || []).map((id) => {
          const f = FX.list_files.find((x) => x.id === id) || {};
          return { id, status: 'moved', fromFolderId: f.folderId, fromPath: f.path };
        });
      case 'get_print_statistics': {
        if (!FX.get_print_statistics) break;
        const st = clone(FX.get_print_statistics);
        if (args.printerId) st.rows = st.rows.filter((r) => String(r.printerId) === String(args.printerId));
        return st;
      }
      case 'plugin:app|version':
        return version;
      case 'plugin:app|name':
        return '3MF Katalog Manager';
      case 'empty_trash_summary':
        return { fileCount: (FX.list_trashed_files || FX.list_trash || []).length, folderCount: 0 };
      case 'get_external_geometry':
        return b64ToBuf(FX.__geometry['5']);
      case 'check_for_update':
        return { currentVersion: FX.get_app_version, latestVersion: FX.get_app_version, updateAvailable: false, releaseUrl: '' };
      case 'import_files':
      case 'import_dropped':
        return { imported: [], duplicateCount: 0, pendingArchives: (FX.inspect_archives || []).map((a) => a.path) };
      case 'archive_target_conflicts':
        return (args.folderNames || []).map(() => false);
      case 'scan_installed_slicers':
        return clone(FX.list_registered_slicers);
      case 'list_file_images':
        return (args.ids || []).map((id) => {
          const f = FX.list_files.find((x) => x.id === id) || {};
          return { id, thumbnailImage: f.thumbnailImage ?? null, renderSnapshotImage: snapshots[id] || f.renderSnapshotImage || null, customImage: f.customImage ?? null };
        });
      case 'start_import':
      case 'start_dropped_import':
      case 'start_adopt_import':
        return { jobId: 'demo-job' };
      case 'get_import_state':
        return window.__demoImportProgress || null;
      case 'get_import_result':
        return window.__demoImportResult || null;
      case 'cancel_import':
        return null;
      case 'check_filament': {
        const st = { '1': 'ok', '2': 'swap', '3': 'short', '5': 'unknown', '6': 'no_data' };
        return (args.ids || args.fileIds || []).map((id) => {
          const status = st[id] || 'ok';
          return { fileId: id, status, needs: status === 'short' ? [{ filamentType: 'PETG', color: null, neededG: 137, status: 'short', missingG: 48.2, spools: [], possible: [] }] : [] };
        });
      }
      case 'get_last_printer_for_file':
        return ['1', '5'].includes(String(args.fileId)) ? { printerName: 'Sovol SV08', endedAt: Math.floor(Date.now() / 1000) - 3 * 86400 } : null;
      case 'get_ui_settings':
      case 'migrate_ui_settings':
        return { schema_version: 1, migrated_from_webview: true, values: clone(uiValues) };
      case 'set_ui_setting':
        if (args.value === null || args.value === undefined) delete uiValues[args.key]; else uiValues[args.key] = args.value;
        return null;
      case 'open_settings_window':
        // no second window in the browser: the app then shows the settings inside the main window
        throw { message: 'no window', expected: true };
    }
    if (Object.prototype.hasOwnProperty.call(FX, cmd)) return clone(FX[cmd]);
    if (Object.prototype.hasOwnProperty.call(DEFAULTS, cmd)) return clone(DEFAULTS[cmd]);
    window.__demoUnknown.push(cmd);
    return null;
  }

  window.__TAURI_INTERNALS__ = window.__TAURI_INTERNALS__ || {};
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = window.__TAURI_EVENT_PLUGIN_INTERNALS__ || {};
  window.__TAURI_INTERNALS__.invoke = invoke;
  window.__TAURI_INTERNALS__.transformCallback = registerCallback;
  window.__TAURI_INTERNALS__.unregisterCallback = (id) => callbacks.delete(id);
  window.__TAURI_INTERNALS__.runCallback = (id, data) => callbacks.get(id) && callbacks.get(id)(data);
  window.__TAURI_INTERNALS__.callbacks = callbacks;
  window.__TAURI_INTERNALS__.metadata = {
    currentWindow: { label: FX.__window || 'main' },
    currentWebview: { windowLabel: FX.__window || 'main', label: FX.__window || 'main' },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener = (_e, id) => callbacks.delete(id);
  // For the recipes: send any Tauri event to the UI
  window.__demoEmit = (event, payload) => {
    for (const h of listeners.get(event) || []) {
      const cb = callbacks.get(h);
      if (cb) cb({ event, id: h, payload });
    }
  };
  // For the recipes: trigger the archive dialog with a file drop
  window.__demoEmitDrop = (paths) => {
    for (const ev of ['tauri://drag-drop']) {
      for (const h of listeners.get(ev) || []) {
        const cb = callbacks.get(h);
        if (cb) cb({ event: ev, id: h, payload: { paths, position: { x: 700, y: 400 } } });
      }
    }
  };
})();
