import { describe, expect, it } from 'vitest';
import settingsWindowRust from '../../src-tauri/src/settings_window.rs?raw';
import tauriLib from '../../src-tauri/src/lib.rs?raw';
import defaultCapability from '../../src-tauri/capabilities/default.json';
import pickerCapability from '../../src-tauri/capabilities/model-picker.json';
import modelPickerRust from '../../src-tauri/src/model_picker_window.rs?raw';
import { MODEL_PICKER_EVENTS } from './modelPicker';
import settingsCapability from '../../src-tauri/capabilities/settings-window.json';
import { SETTINGS_EVENTS, SETTINGS_WRITES, currentWindowLabel, isModelPickerPage, isSettingsChange, isSettingsWindowPage, isSettingsWrite, isSortDirection, isSortKey } from './settingsEvents';
import { SETTINGS_TARGETS, resolveSettingsGoto } from './settingsNav';

describe('the contract between the two sides', () => {
  it('uses the goto event name the Rust side sends', () => {
    expect(settingsWindowRust).toContain(`pub const EVENT_GOTO: &str = "${SETTINGS_EVENTS.goto}";`);
  });
  it('uses the flush event names the Rust side sends and waits for', () => {
    expect(settingsWindowRust).toContain(`pub const EVENT_FLUSH: &str = "${SETTINGS_EVENTS.flush}";`);
    expect(settingsWindowRust).toContain(`pub const EVENT_FLUSHED: &str = "${SETTINGS_EVENTS.flushed}";`);
  });
  it('uses the shown event name the Rust side sends', () => {
    expect(settingsWindowRust).toContain(`pub const EVENT_SHOWN: &str = "${SETTINGS_EVENTS.shown}";`);
  });
  it('has distinct, settings-prefixed event names', () => {
    const names = Object.values(SETTINGS_EVENTS);
    expect(new Set(names).size).toBe(names.length);
    for (const name of names) expect(name).toMatch(/^settings-[a-z-]+$/);
    expect(SETTINGS_EVENTS).toMatchObject({ changed: 'settings-changed', action: 'settings-action', goto: 'settings-goto', mainState: 'settings-main-state', ready: 'settings-ready', flush: 'settings-flush', flushed: 'settings-flushed', shown: 'settings-shown' });
  });
  it('registers every command the front end calls for the settings window, and names the same window label', () => {
    for (const command of ['open_settings_window', 'settings_window_ready', 'focus_main_window', 'close_settings_window', 'get_settings_window_prefs', 'set_settings_window_prefs']) {
      expect(tauriLib).toContain(`settings_window::${command},`);
    }
    expect(settingsWindowRust).toContain('pub const SETTINGS_LABEL: &str = "settings";');
  });
  it('lets the settings window use the event channel only, closes it through a checked command, and keeps the main window capability apart', () => {
    expect(settingsCapability.windows).toEqual(['settings']);
    expect(defaultCapability.windows).toEqual(['main']);
    expect(settingsCapability.permissions).toContain('core:event:default');
    // The window may not destroy itself: `close_settings_window` checks who asks.
    expect(settingsCapability.permissions.some(permission => /destroy|close/.test(permission))).toBe(false);
    expect(settingsCapability.permissions.some(permission => /^(fs|shell|dialog|http|opener|updater)/.test(permission))).toBe(false);
  });
  it('uses the names of the model picker the Rust side uses, and lets that window listen only', () => {
    expect(modelPickerRust).toContain('pub const PICKER_LABEL: &str = "model-picker";');
    expect(modelPickerRust).toContain(`pub const EVENT_CHOSEN: &str = "${MODEL_PICKER_EVENTS.chosen}";`);
    for (const command of ['open_model_picker_window', 'model_picker_ready', 'set_model_picker_title', 'choose_picked_model', 'close_model_picker_window',
      'get_model_picker_prefs', 'set_model_picker_prefs', 'set_model_picker_size']) expect(tauriLib).toContain(`model_picker_window::${command},`);
    expect(pickerCapability.windows).toEqual(['model-picker']);
    expect(pickerCapability.permissions).toEqual(['core:event:allow-listen', 'core:event:allow-unlisten', 'log:default']);
  });
  it('keeps the other windows out of the saved window state file', () => {
    expect(tauriLib).toContain('.with_denylist(&[settings_window::SETTINGS_LABEL, model_picker_window::PICKER_LABEL])');
  });
});

describe('settings writes', () => {
  it('are real desktop commands, so a renamed command cannot silently stop the other window from following', () => {
    const handler = tauriLib.split('generate_handler!')[1].split(']')[0];
    for (const command of SETTINGS_WRITES) expect(handler, command).toMatch(new RegExp(`\\b${command}\\s*,`));
  });
  it('do not include what the main window does all the time', () => {
    for (const command of ['set_favorite', 'add_tag', 'set_print_status', 'set_license', 'rename_file', 'add_printer']) expect(isSettingsWrite(command)).toBe(false);
    expect(isSettingsWrite('set_thingiverse_enabled')).toBe(true);
  });
});

describe('isSettingsChange', () => {
  it('accepts the two shapes and rejects everything else', () => {
    expect(isSettingsChange({ source: 'settings', kind: 'ui', key: '3mf-katalog-theme', value: 'dark' })).toBe(true);
    expect(isSettingsChange({ source: 'main', kind: 'ui', key: 'k', value: null })).toBe(true);
    expect(isSettingsChange({ source: 'main', kind: 'ui', key: 'k', value: 'v', rev: 3 })).toBe(true);
    expect(isSettingsChange({ source: 'main', kind: 'ui', key: 'k', value: 'v', rev: 'x' })).toBe(false);
    expect(isSettingsChange({ source: 'main', kind: 'backend', command: 'set_auto_tagging' })).toBe(true);
    for (const bad of [null, 'x', 1, {}, { source: 'other', kind: 'ui', key: 'k', value: 'v' }, { source: 'model-picker', kind: 'ui', key: 'k', value: 'v' }, { source: 'main', kind: 'ui', key: 5, value: 'v' },
      { source: 'main', kind: 'ui', key: 'k', value: 5 }, { source: 'main', kind: 'backend' }, { source: 'main', kind: 'x', command: 'c' }]) {
      expect(isSettingsChange(bad)).toBe(false);
    }
  });
});

describe('window label', () => {
  it('is the settings window only with the marker in the address', () => {
    expect(currentWindowLabel('')).toBe('main');
    expect(currentWindowLabel('?window=main')).toBe('main');
    expect(currentWindowLabel('?window=settings')).toBe('settings');
    expect(currentWindowLabel('?window=settings&section=slicers')).toBe('settings');
    expect(isSettingsWindowPage('?window=settings')).toBe(true);
    expect(isSettingsWindowPage('')).toBe(false);
    expect(currentWindowLabel('?window=model-picker&current=4')).toBe('model-picker');
    expect(isModelPickerPage('?window=model-picker')).toBe(true);
    expect(isSettingsWindowPage('?window=model-picker')).toBe(false);
    expect(isModelPickerPage('?window=settings')).toBe(false);
  });
});

describe('what the other window may ask for', () => {
  it('only accepts known sort values', () => {
    expect(isSortKey('name')).toBe(true);
    expect(isSortKey('constructor')).toBe(false);
    expect(isSortKey(undefined)).toBe(false);
    expect(isSortDirection('desc')).toBe(true);
    expect(isSortDirection('up')).toBe(false);
  });
  it('resolves a goto name to a target or a section, and nothing else', () => {
    expect(resolveSettingsGoto('sourceFolders')).toEqual({ kind: 'target', target: 'sourceFolders' });
    expect(resolveSettingsGoto('appearance')).toEqual({ kind: 'section', section: 'appearance' });
    for (const bad of ['', 'nope', 'constructor', '__proto__', 'toString', null, undefined, 5, {}]) expect(resolveSettingsGoto(bad)).toBeNull();
    for (const target of Object.keys(SETTINGS_TARGETS)) expect(resolveSettingsGoto(target)?.kind).toBe('target');
  });
});
