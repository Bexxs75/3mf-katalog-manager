import { Channel } from '@tauri-apps/api/core';
import { invoke } from '../transport';

export type AddonState = 'notInstalled' | 'installed' | 'updateAvailable' | 'broken';

export interface AddonStatus {
  /** False where add-ons cannot run (container, unsupported platform). */
  available: boolean;
  state: AddonState;
  installedVersion: string | null;
  appVersion: string;
  sizeBytes: number | null;
  installing: boolean;
}

export type AddonPhase = 'manifest' | 'download' | 'verify' | 'unpack' | 'check';

export interface AddonProgress {
  phase: AddonPhase;
  done: number;
  total: number | null;
}

export interface EngineInfo {
  engine: string;
  version: string;
  protocol: number;
  commands: string[];
  geometry: string | null;
  pingMs: number;
}

const isWeb = () => import.meta.env.VITE_TARGET === 'web';

/** What the web build (and anything else without a backend for add-ons) reports instead of asking. */
export const UNAVAILABLE_ADDON_STATUS: AddonStatus = {
  available: false, state: 'notInstalled', installedVersion: null, appVersion: '', sizeBytes: null, installing: false,
};

const unavailable = () => Promise.reject({ message: 'addonUnavailable', expected: true });

export const getAddonStatus = (): Promise<AddonStatus> =>
  isWeb() ? Promise.resolve(UNAVAILABLE_ADDON_STATUS) : invoke<AddonStatus>('get_addon_status');

export function installAddon(onProgress: (p: AddonProgress) => void): Promise<AddonStatus> {
  if (isWeb()) return unavailable();
  const channel = new Channel<AddonProgress>();
  channel.onmessage = onProgress;
  return invoke<AddonStatus>('install_addon', { onProgress: channel });
}

export const cancelAddonInstall = (): Promise<void> =>
  isWeb() ? Promise.resolve() : invoke<void>('cancel_addon_install');

export const removeAddon = (): Promise<AddonStatus> =>
  isWeb() ? unavailable() : invoke<AddonStatus>('remove_addon');

export const getSplitterEngineInfo = (): Promise<EngineInfo> =>
  isWeb() ? unavailable() : invoke<EngineInfo>('splitter_engine_info');
