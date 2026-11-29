# 3MF Katalog Manager: notes for Claude Code

Tauri 2 desktop app: Rust desktop backend in `src-tauri/`, shared domain logic in `crates/katalog-core/`, React + TypeScript frontend in `src/`, end-to-end tests in `e2e/`. Read [CONTRIBUTING.md](CONTRIBUTING.md) first; this file only adds what an agent tends to get wrong.

## Checks to run before calling something done

Run from the repository root:

```bash
cargo test --workspace --no-default-features && cargo clippy --workspace --no-default-features --all-targets -- -D warnings
npx tsc --noEmit && npx vitest run
```

- Always pass `--no-default-features` to cargo unless Open CASCADE is installed. Code behind `cfg(step-preview)` is then **not compiled**: when you change types it uses, check that code by hand.
- Run tests against a throw-away catalog only (set `XDG_DATA_HOME` to a temp folder). Never point the app or a test at a real catalog: the database stores absolute paths and cleanup actions delete real files.
- Before a release build, delete `node_modules/.vite` and `dist` (stale Vite cache gives old builds).

## Test builds (mandatory)

- Every pre-release or test AppImage/installer of an unreleased branch is built **only** with `tools/build-test-bundle.sh`. It applies `src-tauri/tauri.test.conf.json` (identifier `com.thebexxs.mfkatalogmanager.test`), so the build has its own catalog, settings, trash, backups, logs and single-instance lock. Never build such a bundle with a plain `npm run tauri build`.
- A build whose identifier ends in `.test` never touches the start-menu entry and never updates itself (`src-tauri/src/testbuild.rs`). Keep it that way: any new path, lock or integration must derive from the Tauri identifier, not from a hard-coded `com.thebexxs...` or `~/.local/share/...`.
- Never start a test build against real data; try it with an empty `XDG_DATA_HOME`.

## Conventions that are easy to miss

- Code comments are English and explain **why**. No ticket numbers, finding IDs, version numbers or review rounds in comments.
- Every user-visible string goes through `src/i18n/` and needs German, English, Spanish and French entries plus the type in `types.ts`. Do not hard-code text in components.
- Expected backend errors of migrated actions are codes, not text: add a variant to `ErrorCode` (`crates/katalog-core/src/error_code.rs`; `src-tauri` re-exports it), raise it with `CmdError::coded`/`coded_with` (desktop) or the `coded`/`coded_with` constructors of the core error types (`ReadError`, `ImportError`, `WriteError`, `DbError`) (`params` hold data only, never words), update `src/lib/errorCodes.json` (`cargo test regenerate_shared_list -- --ignored`) and add the `err<Code>` text in all four dictionaries. Many backend errors are still German strings (the remaining actions are planned); do not add new German error text to migrated modules.
- README, CHANGELOG and the user guide are bilingual in one file, English first. Add changelog entries under `[Unreleased]`.
- Keyboard use and screen readers are a requirement, not polish: real buttons, visible focus, ARIA names, and no focus loss after an action.
- Touch only what the task needs. Do not redesign icons, branding or layout while fixing something else.

## Do not do without the maintainer's approval

- Push, merge into `dev/*` or `master`, create tags or releases, or change CI secrets and workflows.
- Add dependencies.
- Talk about a security fix in a public issue, commit message or changelog before it is released (use neutral wording such as "more robust against damaged files").
