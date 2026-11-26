import { Channel } from '@tauri-apps/api/core';
import { invoke } from '../transport';
import type { CutPlane } from '../splitPlanes';
import type { ImportResultDto } from '../../types';

/** `prepare` (the catalog writes the engine's input), then the engine's `read`, `cut`, `write`. */
export type SplitStage = 'prepare' | 'read' | 'cut' | 'write';

export interface SplitProgress {
  stage: SplitStage | string;
  done: number;
  total: number | null;
}

export interface SplitPart {
  index: number;
  triangles: number;
  volumeMm3: number;
  bboxMin: [number, number, number];
  bboxMax: [number, number, number];
  /** Side of every plane, in request order: 1 = side A (in front of the plane), -1 = side B. */
  sides: number[];
  watertight: boolean;
}

export interface SplitResult {
  sessionId: string;
  parts: SplitPart[];
  backend: string;
  /** False for an approximating geometry module: the result is a preview only. */
  exact: boolean;
  capped: boolean;
}

export type PartFormat = '3mf' | 'stl';

export interface SavedParts {
  folder: string;
  fileNames: string[];
  fileIds: string[];
  bundleId: string | null;
  imported: ImportResultDto | null;
}

const isWeb = () => import.meta.env.VITE_TARGET === 'web';
const unavailable = () => Promise.reject({ message: 'addonUnavailable', expected: true });

export function cutPlane(fileId: string, planes: CutPlane[], cap: boolean, onProgress: (p: SplitProgress) => void): Promise<SplitResult> {
  if (isWeb()) return unavailable();
  const channel = new Channel<SplitProgress>();
  channel.onmessage = onProgress;
  return invoke<SplitResult>('splitter_cut_plane', { fileId, planes, cap, onProgress: channel });
}

export const cancelSplit = (): Promise<void> => (isWeb() ? Promise.resolve() : invoke<void>('splitter_cancel'));

export const discardSplit = (sessionId: string): Promise<void> =>
  isWeb() ? Promise.resolve() : invoke<void>('splitter_discard', { sessionId });

export const saveSplitToCatalog = (sessionId: string, indices: number[], format: PartFormat, linkOriginal: boolean, name?: string): Promise<SavedParts> =>
  isWeb() ? unavailable() : invoke<SavedParts>('splitter_save_to_catalog', { sessionId, indices, format, linkOriginal, name: name || null });

export const exportSplitParts = (sessionId: string, indices: number[], format: PartFormat, name?: string): Promise<SavedParts | null> =>
  isWeb() ? unavailable() : invoke<SavedParts | null>('splitter_export_parts', { sessionId, indices, format, name: name || null });
