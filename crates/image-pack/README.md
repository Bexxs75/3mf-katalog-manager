# image-pack

Mechanism for optional manufacturer picture packs ("Bilder-Pakete"). No real pictures live in this
repository: the tests use a made-up placeholder pack (`testdata/`, regenerate with `make_fixtures.py`).

## Pack format

A pack is a ZIP with **flat** entries only:

- `manifest.json` (see below),
- one `*.webp` per picture, longer edge at most 640 px, at most 512 KiB each (all together at most 24 MiB,
  at most 200 pictures; the archive itself at most 32 MiB).

`manifest.json` (unknown fields are refused):

```json
{
  "schema": 1,
  "packId": "example-corp",
  "version": "1.0.0",
  "vendor": "Example Corp.",
  "creditLine": "© Example Corp.",
  "permission": { "text": "Terms of the written permission", "date": "2026-12-07", "termsUrl": "https://example.com/terms" },
  "sourceUrl": "https://example.com/media",
  "images": [
    { "imageId": "example-x1", "file": "example-x1.webp", "sha256": "<hex>", "width": 640, "height": 480,
      "source": "https://example.com/media/x1", "models": ["X1"] }
  ]
}
```

`imageId` is what `imageId` in `src/data/printerTemplates.json` refers to (source list key `bild_id` for
`tools/gen_printer_templates.py`). Only pictures with the rights holder's written permission may go into a pack,
only resized and converted to WebP, never retouched.

## Release files and signing

One rolling release `image-packs` (independent of the app version) carries `image-packs.json`
(`{"schema":1,"packs":[{packId,version,vendor,size,sha256,signature}]}`) and `<packId>-<version>.zip`.
`signature` is the content of the `.zip.sig` written by `tauri signer sign` (same key as updates). The
listing is not signed, the zip is; the signed manifest must name the same pack id and version as the listing.
Nothing is uploaded by this repository's tests; where the files are hosted is decided at release time.

## Behaviour

Installation validates everything in memory, writes into a staging folder inside
`<app data>/image-packs/` and swaps it in with one rename (rollback on failure, leftovers cleaned on the next
install). Pictures are read by `imageId` only, re-checked against the manifest hash on every read.
Debug builds: `MFK_IMAGE_PACK_BASE_URL` and `MFK_UPDATE_PUBKEY` point the download at a local test server and key.
