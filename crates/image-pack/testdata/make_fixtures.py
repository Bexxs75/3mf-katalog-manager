#!/usr/bin/env python3
"""Regenerates the signed dummy picture pack the install tests use.

The pictures are a made-up placeholder (a generated test pattern, no real product). The signing key
is a throwaway made here and discarded; only its public half is kept (test-key.pub), in the same
base64 form `tauri.conf.json` uses. The signature is minisign (prehashed), like `tauri signer sign`.
Needs: python3 with `cryptography`, ffmpeg with libwebp.
"""
import base64, hashlib, json, os, subprocess, tempfile, zipfile
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives import serialization

here = os.path.dirname(os.path.abspath(__file__))
tmp = tempfile.mkdtemp()
webp = os.path.join(tmp, "p.webp")
subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=160x120", "-frames:v", "1", "-c:v", "libwebp", "-quality", "60", webp], check=True)
data = open(webp, "rb").read()
w, h = 160, 120
manifest = {
    "schema": 1, "packId": "dummy-pack", "version": "1.0.0", "vendor": "Fantasy Test Maker",
    "creditLine": "© Fantasy Test Maker (test data, not a real manufacturer)",
    "permission": {"text": "Test fixture: pictures may be used for testing only. No real permission.", "date": "2026-12-07", "termsUrl": "https://example.invalid/terms"},
    "sourceUrl": "https://example.invalid/media",
    "images": [{"imageId": "fantasy-printer-1", "file": "fantasy-printer-1.webp", "sha256": hashlib.sha256(data).hexdigest(),
                "width": w, "height": h, "source": "https://example.invalid/media/fantasy-printer-1", "models": ["Fantasy Printer 1"]}],
}
name = os.path.join(here, "dummy-pack-1.0.0.zip")
with zipfile.ZipFile(name, "w", zipfile.ZIP_DEFLATED) as z:
    for entry, content in (("manifest.json", json.dumps(manifest, indent=2).encode()), ("fantasy-printer-1.webp", data)):
        info = zipfile.ZipInfo(entry, (2020, 1, 1, 0, 0, 0)); info.external_attr = 0o100644 << 16; info.compress_type = zipfile.ZIP_DEFLATED
        z.writestr(info, content)

sk = Ed25519PrivateKey.generate()
pk = sk.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
key_id = os.urandom(8)
pub_text = f"untrusted comment: minisign public key: {key_id[::-1].hex().upper()}\n" + base64.b64encode(b"Ed" + key_id + pk).decode() + "\n"
open(os.path.join(here, "test-key.pub"), "w").write(base64.b64encode(pub_text.encode()).decode() + "\n")
body = open(name, "rb").read()
sig = sk.sign(hashlib.blake2b(body, digest_size=64).digest())
trusted = "timestamp:1 file:dummy-pack-1.0.0.zip"
global_sig = sk.sign(sig + trusted.encode())
sig_text = ("untrusted comment: signature from test key\n" + base64.b64encode(b"ED" + key_id + sig).decode()
            + f"\ntrusted comment: {trusted}\n" + base64.b64encode(global_sig).decode() + "\n")
open(name + ".sig", "w").write(base64.b64encode(sig_text.encode()).decode() + "\n")
print("ok", len(body), "bytes")
