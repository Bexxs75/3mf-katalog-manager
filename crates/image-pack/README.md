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

## Signing key

Packs are signed with their **own** minisign key, not the updater's: the app ships only the public half as
`PACK_PUBKEY` in `src/lib.rs` (same base64 form as `plugins.updater.pubkey`). The private key never goes into this
repository, into logs or into CI output; it lives outside the repo with mode 0600 (and a backup the owner keeps).
Create a key pair once with `npx tauri signer generate -w <path-to-private-key> --ci -p ""` (or with a password; the
`.pub` file next to it is the public key to paste into `PACK_PUBKEY`). The tests never use the production key:
they sign with a throwaway test key (`testdata/test-key.pub`, see `make_fixtures.py`).
Debug builds can take another public key from `MFK_IMAGE_PACK_PUBKEY`.

Sign a finished pack (writes `<pack>.zip.sig` next to it; the value of `signature` in the listing is that file's content):

```
npx tauri signer sign -f <path-to-private-key> -p "<password or empty>" <packId>-<version>.zip
```

## Release files and hosting

`RELEASE_BASE_URL` (`src/lib.rs`) is `https://github.com/Bexxs75/3mf-katalog-manager/releases/download/image-packs`:
the app asks for `<RELEASE_BASE_URL>/image-packs.json` and `<RELEASE_BASE_URL>/<packId>-<version>.zip`, which is exactly
what a **public, published GitHub release with the tag `image-packs`** serves as assets of those names (the redirect
to the asset host is followed). It is one rolling release, independent of the app version:

1. create the release once (tag `image-packs`, not a draft, not marked as the latest release);
2. build the pack (`manifest.json` + WebP files, flat ZIP), sign it as above, compute `size` and `sha256` of the ZIP;
3. write `image-packs.json`, `{"schema":1,"packs":[{packId,version,vendor,size,sha256,signature}]}`, one entry per pack
   (`signature` = content of the `.zip.sig`; the signed manifest must carry the same pack id and version);
4. upload `<packId>-<version>.zip` and `image-packs.json` to that release (replace the listing on every change);
5. check from a clean machine: `curl -L <RELEASE_BASE_URL>/image-packs.json` answers the listing, and the app's
   "Look for available packs" shows the pack.

The listing is not signed, the zip is. Without that release the app answers "not offered (yet)"; nothing here uploads
anything, and the repository's tests never reach the network. A pack can also be installed offline: "Install from file"
takes `<packId>-<version>.zip` with its `.zip.sig` beside it.

## Behaviour

Installation validates everything in memory, writes into a staging folder inside
`<app data>/image-packs/` and swaps it in with one rename (rollback on failure, leftovers cleaned on the next
install). Pictures are read by `imageId` only, re-checked against the manifest hash on every read.
Debug builds: `MFK_IMAGE_PACK_BASE_URL` and `MFK_IMAGE_PACK_PUBKEY` point the download at a local test server and key.
