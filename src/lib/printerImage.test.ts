import { expect, it, vi } from 'vitest';
import { preparePrinterImage, PRINTER_IMAGE_MAX_EDGE, PRINTER_IMAGE_MAX_INPUT_BYTES } from './printerImage';
import type { ImageIo } from './coverImage';

const PNG = [137, 80, 78, 71, 13, 10, 26, 10];
const file = (head: number[], size: number) => new Blob([new Uint8Array([...head, ...new Array(Math.max(0, size - head.length)).fill(0)])]);
const fakeIo = (over: { width?: number; height?: number; sizes?: (number | null)[]; decode?: ImageIo['decode'] } = {}) => {
  const sizes = [...(over.sizes ?? [30_000])];
  const io: ImageIo = {
    decode: over.decode ?? (async () => ({ width: over.width ?? 4000, height: over.height ?? 3000 })),
    hasTransparency: async () => false,
    encode: vi.fn(async (_i, _w, _h, type) => {
      const size = sizes.shift();
      return size == null ? null : new Blob([new Uint8Array(size)], { type });
    }),
  };
  return io;
};
const failsWith = async (promise: Promise<unknown>, code: string) =>
  expect(await promise.then(() => null, e => e)).toEqual({ message: code, expected: true });

it('shrinks the longer edge to 640 px, writes WebP and returns Base64', async () => {
  const io = fakeIo({ width: 4000, height: 3000, sizes: [3] });
  const base64 = await preparePrinterImage(file(PNG, 100_000), io);
  expect(io.encode).toHaveBeenCalledWith(expect.anything(), PRINTER_IMAGE_MAX_EDGE, 480, 'image/webp', 0.85);
  expect(base64).toBe(btoa('\0\0\0'));
  const tall = fakeIo({ width: 1000, height: 3200, sizes: [3] });
  await preparePrinterImage(file(PNG, 100_000), tall);
  expect(tall.encode).toHaveBeenCalledWith(expect.anything(), 200, PRINTER_IMAGE_MAX_EDGE, 'image/webp', 0.85);
});

it('does not enlarge a small picture', async () => {
  const io = fakeIo({ width: 300, height: 200, sizes: [3] });
  await preparePrinterImage(file(PNG, 1000), io);
  expect(io.encode).toHaveBeenCalledWith(expect.anything(), 300, 200, 'image/webp', 0.85);
});

it('lowers the quality, then falls back to PNG where WebP cannot be written', async () => {
  const slow = fakeIo({ sizes: [2_000_000, 900_000] });
  await preparePrinterImage(file(PNG, 1000), slow);
  expect(slow.encode).toHaveBeenLastCalledWith(expect.anything(), 640, 480, 'image/webp', 0.7);
  const noWebp = fakeIo({ sizes: [null, 5_000] });
  await preparePrinterImage(file(PNG, 1000), noWebp);
  expect(noWebp.encode).toHaveBeenLastCalledWith(expect.anything(), 640, 480, 'image/png', 0.85);
});

it('refuses files over 5 MB, other formats and unreadable or still too big pictures with the translatable codes', async () => {
  await failsWith(preparePrinterImage(file(PNG, PRINTER_IMAGE_MAX_INPUT_BYTES + 1), fakeIo()), 'imageUploadTooLarge');
  await failsWith(preparePrinterImage(file([0x47, 0x49, 0x46, 0x38], 1000), fakeIo()), 'imageUploadUnsupported');
  await failsWith(preparePrinterImage(file(PNG, 1000), fakeIo({ decode: async () => { throw new Error('bad'); } })), 'imageUploadUnreadable');
  await failsWith(preparePrinterImage(file(PNG, 1000), fakeIo({ width: 0, height: 0 })), 'imageUploadUnreadable');
  await failsWith(preparePrinterImage(file(PNG, 1000), fakeIo({ sizes: [3e6, 3e6, 3e6, 3e6] })), 'imageUploadUnreadable');
  await preparePrinterImage(file(PNG, PRINTER_IMAGE_MAX_INPUT_BYTES), fakeIo());
});
