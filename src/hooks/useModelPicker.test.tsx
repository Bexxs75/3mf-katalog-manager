import { act, renderHook, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { LanguageProvider } from '../i18n/LanguageContext';
import { makeModelFile } from '../test/factories';
import type { ModelFile } from '../types';
import { useModelPicker } from './useModelPicker';

const bus = vi.hoisted(() => ({ chosen: undefined as undefined | ((event: { payload: unknown }) => void), emit: vi.fn(async () => {}), listenFails: false }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('../lib/events', () => ({ emit: bus.emit, listen: vi.fn(async (_name: string, handler: typeof bus.chosen) => { if (bus.listenFails) throw new Error('no'); bus.chosen = handler; return () => { bus.chosen = undefined; }; }) }));

const model = (id: string, name: string) => makeModelFile({ id, name, path: `/x/${name}`, fileType: name.split('.').pop() });
const models = [model('1', 'Box.stl'), model('2', 'Teil.gcode')];
const wrapper = ({ children }: { children: ReactNode }) => <LanguageProvider>{children}</LanguageProvider>;
const onPick = vi.fn();
const start = async () => {
  const hook = renderHook(({ list }: { list: ModelFile[] }) => useModelPicker({ models: list, folders: NONE, currentId: '1', onPick }), { wrapper, initialProps: { list: models } });
  await act(async () => {});
  return hook;
};
const NONE: never[] = [];
const called = (command: string) => vi.mocked(invoke).mock.calls.filter(([name]) => name === command).length;

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  vi.stubGlobal('__TAURI_INTERNALS__', {});
  vi.mocked(invoke).mockReset().mockResolvedValue(null);
  onPick.mockReset(); bus.emit.mockClear(); bus.listenFails = false;
});
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });

it('opens a window and passes a choice on only when the model exists and can be split', async () => {
  const { result } = await start();
  act(() => result.current.open());
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('open_model_picker_window', { current: '1', title: 'Modell wählen' }));
  expect(result.current.dialogOpen).toBe(false);
  for (const id of ['2', 'gone', undefined]) act(() => bus.chosen!({ payload: { id } }));
  expect(onPick).not.toHaveBeenCalled();
  act(() => bus.chosen!({ payload: { id: '1' } }));
  expect(onPick).toHaveBeenCalledExactlyOnceWith({ id: '1', name: 'Box.stl' });
});

it('ignores a choice while no window is open', async () => {
  const { result } = await start();
  act(() => bus.chosen!({ payload: { id: '1' } }));
  act(() => result.current.open());
  await waitFor(() => expect(called('open_model_picker_window')).toBe(1));
  act(() => result.current.close());
  act(() => bus.chosen!({ payload: { id: '1' } }));
  expect(onPick).not.toHaveBeenCalled();
});

it.each(['window', 'listener'])('uses the dialog when the %s fails', async what => {
  if (what === 'window') vi.mocked(invoke).mockImplementation(async command => { if (command === 'open_model_picker_window') throw new Error('no window'); return null; });
  else bus.listenFails = true;
  const { result } = await start();
  act(() => result.current.open());
  await waitFor(() => expect(result.current.dialogOpen).toBe(true));
  act(() => result.current.close());
  expect(result.current.dialogOpen).toBe(false);
});

it('uses the dialog outside the desktop app', async () => {
  vi.unstubAllGlobals();
  const { result } = await start();
  act(() => result.current.open());
  expect(result.current.dialogOpen).toBe(true);
  expect(called('open_model_picker_window')).toBe(0);
});

it('closes the window with the splitter, also one that was still being created', async () => {
  let finish!: () => void;
  vi.mocked(invoke).mockImplementation(command => command === 'open_model_picker_window' ? new Promise(resolve => { finish = () => resolve(null); }) : Promise.resolve(null));
  const { result, unmount } = await start();
  act(() => result.current.open());
  await waitFor(() => expect(called('open_model_picker_window')).toBe(1));
  unmount();
  const before = called('close_model_picker_window');
  await act(async () => { finish(); });
  expect(called('close_model_picker_window')).toBeGreaterThan(before);
});

it('tells the open window about a changed catalog, once for several changes', async () => {
  const { result, rerender } = await start();
  vi.useFakeTimers();
  rerender({ list: [...models] });
  act(() => { vi.advanceTimersByTime(1000); });
  expect(bus.emit).not.toHaveBeenCalled();
  act(() => result.current.open());
  rerender({ list: [...models] });
  act(() => { vi.advanceTimersByTime(100); });
  rerender({ list: [...models] });
  act(() => { vi.advanceTimersByTime(1000); });
  expect(bus.emit).toHaveBeenCalledExactlyOnceWith('model-picker-catalog-changed');
});
