# Walking Skeleton Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A thin vertical slice: a Tauri 2 window whose React UI creates and opens a universe folder through the Rust core, with typed IPC, push change events, minimal capabilities, and installers built in CI on Windows, Linux and macOS.

**Architecture:** A Cargo workspace. The `sws-core` library owns all logic and storage and knows nothing about Tauri. `sws-cli` and `app/src-tauri` are thin adapters over it. The React UI calls a few Tauri commands; their TypeScript types are generated from Rust with ts-rs. Core changes reach the UI as one Tauri event.

**Tech Stack:**
- Rust 1.100 with tauri 2.13, rusqlite 0.44 (`bundled`), ts-rs 12, thiserror 2, serde/serde_json, uuid 1 (`v7`)
- Node 26 with @tauri-apps/cli and @tauri-apps/api 2.13, React 19, Vite 8, TypeScript, Vitest 5

**Spec:** GitHub issue #5. Also [ADR-0002](../../adr/0002-application-architecture.md), [ADR-0003](../../adr/0003-storage-sqlite-per-universe.md), [components.md](../../architecture/components.md) ("Proposed code layout (M1)").

## Global Constraints
- Code layout:
  - `crates/sws-core`: logic, storage, services
  - `crates/sws-cli`: headless commands
  - `app/src-tauri`: thin command and event layer
  - `app/ui`: React + TypeScript (Vite)
- `sws-core` has no dependency on Tauri, and no network dependencies at all.
- A universe is a folder holding `universe.sqlite`, with an `assets/` subfolder created empty. SQLite runs in WAL mode with `foreign_keys=ON`.
- Tauri capabilities: `core:default` only. No shell, HTTP, fs or dialog plugins. The UI never touches the filesystem; Rust does.
- No network calls anywhere. The app must work with networking disabled.
- Every acceptance criterion is shown by an automated test or a documented manual run, with its evidence level. Static inspection does not count.
- Tests never use the owner's settings. Fixtures are generic ("Test Universe").
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus
1. **Creating a universe in a folder that already holds one.** Expect it to be refused with `AlreadyExists` and the existing file left untouched. Tested in Task 1 (`create_refuses_existing`).
2. **Opening a folder with no `universe.sqlite`.** Expect `NotAUniverse`, and no file created. Tested in Task 1 (`open_missing_is_error_and_creates_nothing`).
3. **Paths with spaces and non-ASCII characters**, like this checkout, `F:\Worldbuilding App`. Expect them to work. Tested in Task 1 (`paths_with_spaces_and_unicode`).
4. **A universe whose `schema_version` is newer than the app supports.** Expect it to be refused with `UnsupportedSchema`, never migrated or written. Tested in Task 1 (`newer_schema_refused`).
5. **A core error during a UI command.** Expect a readable message in the UI, not a hang or crash. The command returns the typed `CoreError` serialised as `{kind, message}`, and the UI shows `message`. Tested in Task 3 (Vitest, `shows_core_error`) and in the manual run (Task 4).

---

### Task 1: Rust workspace and `sws-core` universe lifecycle

**Files:**
- Create:
  - `Cargo.toml` (workspace: `crates/*`, `app/src-tauri`)
  - `rust-toolchain.toml` (channel `1.100`)
  - `crates/sws-core/Cargo.toml`
  - `crates/sws-core/src/lib.rs`
  - `crates/sws-core/src/universe.rs`
  - `crates/sws-core/src/error.rs`
  - `crates/sws-core/src/events.rs`
  - `crates/sws-core/migrations/0001_init.sql`
- Test: `crates/sws-core/tests/universe.rs`

**Interfaces (produces):**
- `pub struct UniverseInfo { pub id: String, pub name: String, pub path: String, pub schema_version: u32, pub created_at: String }`
  - Derives `Serialize, Deserialize, Clone, Debug, PartialEq, ts_rs::TS`.
  - `#[ts(export)]` writes to `app/ui/src/bindings/`, set with `TS_RS_EXPORT_DIR` in `.cargo/config.toml`.
- `pub enum CoreError { AlreadyExists(String), NotAUniverse(String), UnsupportedSchema { found: u32, supported: u32 }, Io(String), Db(String) }`
  - Uses thiserror.
  - Serialises as `{ "kind": "<variant>", "message": "<Display text>" }`; the TS type is `CoreErrorDto { kind: string, message: string }`.
- `pub const SCHEMA_VERSION: u32 = 1;`
- `pub struct Universe` with three methods:
  - `create(dir: &Path, name: &str) -> Result<Universe, CoreError>`
  - `open(dir: &Path) -> Result<Universe, CoreError>`
  - `info(&self) -> UniverseInfo`
- `pub enum CoreEvent { UniverseOpened(UniverseInfo) }` (serde tag `"type"`, ts-rs export).
- `pub trait EventSink: Send + Sync { fn emit(&self, event: CoreEvent); }`
- Methods that change state take `&dyn EventSink`:
  - `Universe::create_with(dir, name, sink)`
  - `Universe::open_with(dir, sink)`
  - `create` and `open` call these with a no-op sink.

`0001_init.sql` creates `universe_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL)` and seeds `id` (UUIDv7), `name`, `created_at` (RFC 3339 UTC) and `schema_version`. The M0 tables arrive in later issues.

- [ ] **Step 1: Write the failing tests** in `tests/universe.rs`, each using `tempfile::tempdir()`:
  - `create_then_open_roundtrips`: `open(dir).info() == create(dir, "Test Universe").info()`. `schema_version == 1`, and `dir/assets` is a directory.
  - `create_refuses_existing`: a second `create` returns `Err(AlreadyExists(_))`, and `open` afterwards still returns the first universe's `id`.
  - `open_missing_is_error_and_creates_nothing`: `open(empty_dir)` returns `Err(NotAUniverse(_))`, and the folder stays empty.
  - `paths_with_spaces_and_unicode`: create and open under `tmp/"Wörld Bùilding ☆"`.
  - `newer_schema_refused`: create, set `schema_version` to `2` with rusqlite, then `open` returns `Err(UnsupportedSchema{found:2,supported:1})`. The file's mtime is unchanged.
  - `events_are_emitted`: a recording sink receives exactly one `UniverseOpened` from each of `create_with` and `open_with`.
  - `error_serialises_as_kind_and_message`: `serde_json::to_value(CoreError::NotAUniverse("x".into()))` has `kind == "NotAUniverse"` and a non-empty `message`.
- [ ] **Step 2:** Run `cargo test -p sws-core`. Expected: compile failure (types not defined).
- [ ] **Step 3: Implement.** `open` checks `schema_version` on a read-only connection before opening read-write. `create` refuses if `universe.sqlite` exists, and creates the folder (`create_dir_all`) when missing.
- [ ] **Step 4:** Run `cargo test -p sws-core`. Expected: 7 passed. Then `cargo clippy -p sws-core -- -D warnings` must be clean.
- [ ] **Step 5:** Commit: "sws-core: universe create/open with schema guard and events".

### Task 2: `sws-cli`

**Files:**
- Create: `crates/sws-cli/Cargo.toml`, `crates/sws-cli/src/main.rs`
- Test: `crates/sws-cli/tests/cli.rs`, using `assert_cmd`

**Interfaces:**
- Consumes `Universe::create`, `Universe::open` and `UniverseInfo` from Task 1.
- Produces two commands, both printing `UniverseInfo` as JSON to stdout:
  - `sws init <DIR> --name <NAME>`
  - `sws info <DIR>`
- Errors print `CoreError`'s `Display` to stderr with exit code 1. Argument parsing uses `std::env::args`; this does not need clap.

- [ ] **Step 1: Write the failing tests:**
  - `init_then_info`: both exit 0, and the JSON `id` values match.
  - `info_on_empty_dir_fails`: exit code 1, and stderr contains "not a universe".
- [ ] **Step 2:** Run `cargo test -p sws-cli`. Expected: FAIL.
- [ ] **Step 3:** Implement `main`.
- [ ] **Step 4:** Run `cargo test -p sws-cli`. Expected: 2 passed.
- [ ] **Step 5:** Commit: "sws-cli: init and info".

### Task 3: Tauri app and React UI

**Files:**
- Create: `app/src-tauri/` (Cargo.toml with package name `sws-app`, build.rs, tauri.conf.json, capabilities/default.json, src/main.rs, src/lib.rs, icons/)
- Create: `app/ui/` (package.json, vite.config.ts, tsconfig.json, index.html, src/main.tsx, src/App.tsx, src/api.ts, src/bindings/*.ts generated and committed)
- Create: `app/ui/src/App.test.tsx`
- Create: `.cargo/config.toml`

**Interfaces:**
- Consumes `Universe::create_with`, `Universe::open_with`, `CoreEvent`, `EventSink` and `CoreErrorDto` from Task 1.
- Produces two Tauri commands, both returning `Result<UniverseInfo, CoreError>`:
  - `create_universe(path: String, name: String)`
  - `open_universe(path: String)`
- The open universe is held in `tauri::State<Mutex<Option<Universe>>>`.
- `TauriSink(AppHandle)` implements `EventSink` by calling `app.emit("core-event", event)`.
- `app/ui/src/api.ts` exports:
  - `createUniverse(path: string, name: string): Promise<UniverseInfo>`
  - `openUniverse(path: string): Promise<UniverseInfo>`
  - `onCoreEvent(cb: (e: CoreEvent) => void): Promise<() => void>`
  - All take their types from `./bindings`.

UI scope:
- One screen with a path field, a name field and buttons Create and Open.
- A status line driven **only** by `core-event`, not by command return values. This proves events arrive without polling.
- An error area showing `CoreErrorDto.message`.
- Labelled inputs and keyboard-operable buttons (accessibility baseline).
- `tauri.conf.json`: identifier `app.sws.studio`, product name "Systemic Worldbuilding Studio", CSP `default-src 'self'; style-src 'self' 'unsafe-inline'`.
- `capabilities/default.json`: permissions `["core:default"]`, with no plugins registered.

- [ ] **Step 1: Write the failing Vitest tests** in `App.test.tsx`. Mock `@tauri-apps/api/core` `invoke` and `@tauri-apps/api/event` `listen`.
  - `shows_core_error`: `invoke` rejects with `{kind:"NotAUniverse", message:"F:/x is not a universe"}`. After clicking Open, the text "F:/x is not a universe" is visible.
  - `status_follows_core_event`: the listener callback is called with `{type:"UniverseOpened", ...info}`, after which the status shows the universe name.
- [ ] **Step 2:** Run `npm test --prefix app/ui`. Expected: FAIL.
- [ ] **Step 3:** Implement the UI, the commands and `TauriSink`. Run `cargo test -p sws-core` to regenerate the bindings, then commit them.
- [ ] **Step 4:** Run `npm test --prefix app/ui`. Expected: 2 passed. `npx tsc --noEmit` must be clean, and `cargo build -p sws-app` must succeed.
- [ ] **Step 5:** Add a capability check to `app/src-tauri/tests/capabilities.rs`. It parses `capabilities/default.json` and `tauri.conf.json`, and asserts that permissions equal `["core:default"]`, the CSP contains no `http:`, and `plugins` is empty.
- [ ] **Step 6:** Commit: "app: Tauri shell with typed commands and core events".

### Task 4: CI installers, manual run, docs

**Files:**
- Modify: `.github/workflows/ci.yml`. Add job `app` with matrix `windows-latest`, `ubuntu-22.04` and `macos-latest`. It runs:
  1. Linux dependencies: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`
  2. `cargo test --workspace`
  3. `npm ci` and `npm test` in `app/ui`
  4. `npm run tauri build` in `app/ui`
  5. `actions/upload-artifact` with the bundle folder
- Add a `bindings-fresh` step: regenerate the ts-rs bindings, then `git diff --exit-code app/ui/src/bindings`.
- Create: `docs/process/manual-test-log.md`
- Modify: `README.md` (build and run instructions), `CHANGELOG.md`, `KNOWN_ISSUES.md`

- [ ] **Step 1:** Run `npm run tauri dev --prefix app/ui` locally on Windows. In the running window:
  1. Create a universe at a path with a space.
  2. Open it again.
  3. Open an empty folder and see the error.
  4. The **owner** switches on airplane mode (a system setting, so the agent does not change it). Restart the app and repeat steps 1–2; the owner then switches networking back on.
  5. Record the results, date and OS in `manual-test-log.md` as evidence level "manual run".
- [ ] **Step 2:** Run `npm run tauri build --prefix app/ui` locally. An installer must appear under `target/release/bundle/`.
- [ ] **Step 3:** Push and open the PR. CI must pass on all three OS, with installers as artifacts.
- [ ] **Step 4:** Commit and push: "CI: app build and installers on three OS".
