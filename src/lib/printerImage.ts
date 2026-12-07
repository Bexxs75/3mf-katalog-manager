import { browserImageIo, signature, type ImageIo } from './coverImage';

/** A chosen photo may be this large; it is shrunk before it is stored. */
export const PRINTER_IMAGE_MAX_INPUT_BYTES = 5 * 1024 * 1024;
/** Longer edge of the stored photo. */
export const PRINTER_IMAGE_MAX_EDGE = 640;
/** What the backend accepts at most; a photo that stays bigger after shrinking is refused. */
const STORED_MAX_BYTES = 1024 * 1024;
const QUALITIES = [0.85, 0.7, 0.5];

const fail = (code: 'imageUploadTooLarge' | 'imageUploadUnsupported' | 'imageUploadUnreadable') => ({ message: code, expected: true });

async function toBase64(blob: Blob): Promise<string> {
  const data = new Uint8Array(await blob.arrayBuffer());
  let binary = '';
  for (let i = 0; i < data.length; i += 8192) binary += String.fromCharCode(...data.subarray(i, i + 8192));
  return btoa(binary);
}

/**
 * Turns a chosen photo (PNG, JPEG or WebP, at most 5 MB) into the Base64 text that is stored: the longer
 * edge at most 640 px, as WebP (PNG where the browser cannot write WebP). Fails with the translatable
 * image error codes of the backend, never by sending the original on.
 */
export async function preparePrinterImage(file: Blob, io: ImageIo = browserImageIo): Promise<string> {
  if (file.size > PRINTER_IMAGE_MAX_INPUT_BYTES) throw fail('imageUploadTooLarge');
  if (!(await signature(file))) throw fail('imageUploadUnsupported');
  try {
    const image = await io.decode(file);
    const { width, height } = image;
    if (!(width > 0 && height > 0)) throw new Error('empty');
    const scale = Math.min(1, PRINTER_IMAGE_MAX_EDGE / Math.max(width, height));
    const w = Math.max(1, Math.round(width * scale));
    const h = Math.max(1, Math.round(height * scale));
    for (const type of ['image/webp', 'image/png']) {
      for (const quality of QUALITIES) {
        const blob = await io.encode(image, w, h, type, quality);
        if (!blob) break;
        if (blob.size <= STORED_MAX_BYTES) return await toBase64(blob);
        // PNG ignores the quality, so one attempt is enough.
        if (type === 'image/png') break;
      }
    }
  } catch { /* reported as unreadable below */ }
  throw fail('imageUploadUnreadable');
}
