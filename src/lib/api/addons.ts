import { invoke } from '../transport';

export type AddonState = 'notInstalled' | 'installed';

export interface AddonStatus {
  /** False where add-ons cannot run (container, unsupported platform). */
  available: boolean;
  state: AddonState;
  installedVersion: string | null;
  appVersion: string;
  sizeBytes: number | null;
  installing: boolean;
}

export interface EngineInfo {
  engine: string;
  version: string;
  protocol: number;
  commands: string[];
  /** Optional engine abilities (e.g. `connector_tilt`); older engines send none. */
  features?: string[];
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

export const getSplitterEngineInfo = (): Promise<EngineInfo> =>
  isWeb() ? unavailable() : invoke<EngineInfo>('splitter_engine_info');
