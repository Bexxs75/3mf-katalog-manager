# Third-party licences (draft)

Draft for distributing binaries that contain `splitter-engine`. Before a release, regenerate
the list from `Cargo.lock` (e.g. with `cargo about` or `cargo deny list`) and attach the full
licence texts listed below.

## Always included (pure Rust build)

| Component | Version | Licence | Source |
|-----------|---------|---------|--------|
| spade | 2.15.1 | MIT OR Apache-2.0 | https://github.com/Stoeoef/spade |
| robust | 1.2.0 | MIT OR Apache-2.0 | https://github.com/georust/robust |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | https://github.com/rust-num/num-traits |
| smallvec | 1.16.6 | MIT OR Apache-2.0 | https://github.com/servo/rust-smallvec |
| hashbrown | 0.16.1 | MIT OR Apache-2.0 | https://github.com/rust-lang/hashbrown |
| allocator-api2 | 0.2.22 | MIT OR Apache-2.0 | https://github.com/zakarumych/allocator-api2 |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/equivalent |
| foldhash | 0.2.0 | Zlib | https://github.com/orlp/foldhash |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | https://github.com/dtolnay/thiserror |
| log | 0.4.35 | MIT OR Apache-2.0 | https://github.com/rust-lang/log |

Build-time only (not in the binary): autocfg, proc-macro2, quote, syn, thiserror-impl,
unicode-ident ((MIT OR Apache-2.0) AND Unicode-3.0).

## Additionally with feature `manifold`

| Component | Version | Licence | Source |
|-----------|---------|---------|--------|
| manifold-csg | 0.4.2 | Apache-2.0 OR MIT | crates.io |
| manifold-csg-sys | 3.5.106 | Apache-2.0 OR MIT | crates.io |
| Manifold (C++) | v3.5.5 | Apache-2.0 | https://github.com/elalish/manifold |
| Clipper2 (C++) | commit 46f639177fe4 | BSL-1.0 | https://github.com/AngusJohnson/Clipper2 |
| libstdc++ / libgcc_s (system, dynamic) | — | GPL-3.0 with GCC Runtime Library Exception | system |

Build-time only: cc, cmake, shlex, find-msvc-tools (MIT OR Apache-2.0).

## Obligations (summary, not legal advice)

- **MIT / Zlib / BSL-1.0**: keep the copyright notice and licence text in the distribution
  (BSL-1.0 does not require this for binary-only distribution, ship it anyway).
- **Apache-2.0** (Manifold): ship the licence text (v3.5.5 has no `NOTICE` file). The
  manifold-csg-sys build script can apply carry patches to Manifold; none are shipped in
  3.5.106 (no patches directory), so Manifold is built unmodified. Re-check on upgrade.
- **GCC runtime**: covered by the runtime exception; no obligations for our code.

## Licence texts to attach

MIT, Apache-2.0, Zlib, BSL-1.0, Unicode-3.0 (only if unicode-ident ends up in a shipped
artifact; currently build-time only).
