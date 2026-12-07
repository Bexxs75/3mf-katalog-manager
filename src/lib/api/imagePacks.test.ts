import { beforeEach, expect, it, vi } from 'vitest';

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('../transport', () => ({ invoke }));

import { imagePackImage, installImagePack, installImagePackFile, listAvailableImagePacks, listImagePacks, removeImagePack } from './imagePacks';

beforeEach(() => invoke.mockReset().mockResolvedValue([]));

it('calls the commands by id and name, never with a path for pictures', async () => {
  await listImagePacks();
  await listAvailableImagePacks();
  await installImagePack('dummy-pack');
  await installImagePackFile('/tmp/dummy.zip');
  await removeImagePack('dummy-pack');
  await imagePackImage('fantasy-1');
  expect(invoke.mock.calls).toEqual([
    ['list_image_packs'], ['list_available_image_packs'], ['install_image_pack', { packId: 'dummy-pack' }],
    ['install_image_pack_file', { path: '/tmp/dummy.zip' }], ['remove_image_pack', { packId: 'dummy-pack' }], ['image_pack_image', { imageId: 'fantasy-1' }],
  ]);
});
