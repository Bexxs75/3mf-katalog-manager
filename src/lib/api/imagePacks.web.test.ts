import { describe, expect, it, vi } from 'vitest';

vi.stubEnv('VITE_TARGET', 'web');
const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('../transport', () => ({ invoke }));

import { imagePackImage, installImagePack, installImagePackFile, listAvailableImagePacks, listImagePacks, removeImagePack } from './imagePacks';

describe('picture packs in the web build', () => {
  it('lists none and never talks to a backend', async () => {
    expect(await listImagePacks()).toEqual([]);
    expect(invoke).not.toHaveBeenCalled();
  });
  it('refuses install, remove, search and picture reads as unavailable', async () => {
    const refused = { message: 'imagePackUnavailable', expected: true };
    await expect(listAvailableImagePacks()).rejects.toEqual(refused);
    await expect(installImagePack('x-pack')).rejects.toEqual(refused);
    await expect(installImagePackFile('/tmp/x.zip')).rejects.toEqual(refused);
    await expect(removeImagePack('x-pack')).rejects.toEqual(refused);
    await expect(imagePackImage('x')).rejects.toEqual(refused);
    expect(invoke).not.toHaveBeenCalled();
  });
});
