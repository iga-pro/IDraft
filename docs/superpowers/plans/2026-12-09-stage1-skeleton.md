# IDraft Stage 1 «Skeleton» Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Tauri 2 desktop app with a Tauri-free Rust core (command registry, undo/redo, project files), a themed trilingual React UI, self-integrity check + verified auto-update, and CI that publishes Windows/Linux installers only when everything is green.

**Architecture:** `crates/idraft-core` owns the document, the command registry and history; every project action is a registered command. `crates/idraft-integrity` hashes the app's own files and checks them against `SHA256SUMS.json` from GitHub Releases. `apps/desktop/src-tauri` (crate `idraft-desktop`, binary `idraft`) is a thin shell exposing `execute_command` / `list_commands` / `get_state` to the React UI in `apps/desktop/src`.

**Tech Stack:** Rust 1.97 (edition 2024), Tauri 2.13 (+ plugins dialog 2.9, opener 2.7, updater 2.14, clipboard-manager 2.5, store 2.5), schemars 1.x, serde_json, thiserror 2, sha2, ureq (rustls); pnpm 10, React 19, Vite, TypeScript, Tailwind 4, Zustand 5, i18next + react-i18next, qrcode, @noble/hashes, Vitest; WebdriverIO + tauri-driver for e2e.

**Spec:** `docs/superpowers/specs/2026-12-09-stage1-skeleton-design.md`

## Global Constraints

- Core crates must not depend on `tauri` or any UI crate.
- Every project action goes through the command registry; UI never mutates project state directly.
- No `TODO`/mock/stub in code declared done; unfinished things go to `STATUS.md`.
- App identifier `ru.iga-pro.idraft`; productName `IDraft`; publisher `IgaTheDev`; homepage `https://iga-pro.ru`; binary name `idraft`.
- Official sources (exact URLs): `https://iga-pro.ru/idraft`, `https://github.com/iga-pro/IDraft`.
- Manifest URL: `https://github.com/iga-pro/IDraft/releases/download/v<version>/SHA256SUMS.json`.
- Official build ⇔ compile-time env `IDRAFT_OFFICIAL_BUILD=1` (release workflow only).
- Integrity warning close button disabled for exactly 7 seconds; shown on every launch while mismatched.
- Update is installed only if Tauri signature AND sha256 (from the new version's `SHA256SUMS.json`) both pass.
- Donation addresses (verbatim): BTC `bc1pyycvvpd8f4d5uehaktqlmkgfsyged7ezlj3cvvf4t32lwwttcdnqhmh8n9`; ETH `0x0d6cE68A0E0a0F9De39Db67B909B2f99B0358Df7`; TON (Toncoin, GRAM, USDT on TON) `UQCVmgKDi8aYhZojkTXYvy93tJDVKxQOpmbFSeBmEXxmFEwH`.
- Languages: `en`, `ru`, `zh-CN`; default = system language if one of them, else `en`. No hardcoded UI strings.
- Docs bilingual (`X.md` English + `X.ru.md` Russian); code comments and commits in English, Conventional Commits.
- Targets: Windows 10+ x64, Linux x86_64 built on `ubuntu-22.04`. NSIS per-user install; MSI per-machine.
- Stage 1 versions are `0.0.x`. Tags are pushed only by the owner or with the owner's explicit permission.
- Run all tests before every commit.

**Discovered during planning (spec amendment):** the Tauri 2 bundler patches the binary with its bundle type, so the `idraft` binary differs between `.exe`/`.msi`/`.deb`/`.rpm`. Manifest entries are therefore per package (`package` field), and the app matches against its own bundle type (`tauri::utils::platform::bundle_type()`); the spec's "binaries must be identical across packages" check is replaced by "every package has a binary entry".

## Review Focus

1. Opening a corrupt, non-IDraft or newer-format file → clear localized error; the currently open project is untouched.
2. Save failure (unwritable path, missing dir) → error shown, existing file on disk unchanged (atomic write), project stays dirty.
3. New / Open / window close with unsaved changes → user is asked "discard unsaved changes?" before anything is lost.
4. Integrity/update network slow or hanging → app is fully usable; check times out after 10 s and reports "not checked".
5. A command that fails inside a transaction or on its own leaves the document exactly as before; undo is refused while a transaction is open.

---

### Task 1: Monorepo scaffold + core document model with change recording

**Files:**
- Create: `Cargo.toml` (workspace: `crates/*`, `apps/desktop/src-tauri`; `resolver = "3"`; shared `[workspace.package]` version `0.0.1`, edition 2024, license MIT), `rust-toolchain.toml` (channel `stable`), `.gitignore`, `rustfmt.toml`
- Create: `crates/idraft-core/Cargo.toml`, `src/lib.rs`, `src/model/mod.rs`, `src/model/document.rs`, `src/model/change.rs`, `src/error.rs`

**Interfaces:**
- Produces:
  - `pub const FORMAT_VERSION: u32 = 1;`
  - `pub struct ProjectMeta { pub id: String /* uuid v4 */, pub name: String, pub created_at: String /* RFC 3339 UTC */ }`
  - `pub struct EntityId(pub String)` (uuid v4), `pub enum Entity` (`#[serde(tag = "type")]`, `#[non_exhaustive]`; stage 1 has only a `#[cfg(test)] Note { text: String }` variant)
  - `pub struct Document { pub meta: ProjectMeta, pub entities: BTreeMap<EntityId, Entity> }`, `Document::new(name: &str) -> Document`
  - `pub enum Target { Meta, Entity(EntityId) }`
  - `pub struct Change { pub target: Target, pub before: Option<serde_json::Value>, pub after: Option<serde_json::Value> }` — `before: None` = insert, `after: None` = remove
  - `Document::apply(&mut self, change: &Change, dir: Direction) -> Result<(), CoreError>` with `pub enum Direction { Forward, Backward }`
  - `pub struct Recorder<'a>` (records changes while mutating): `set_meta(&mut self, f: impl FnOnce(&mut ProjectMeta))`, `insert(&mut self, e: Entity) -> EntityId`, `update(&mut self, id: &EntityId, f: impl FnOnce(&mut Entity)) -> Result<(), CoreError>`, `remove(&mut self, id: &EntityId) -> Result<Entity, CoreError>`, `into_changes(self) -> Vec<Change>`
  - `pub struct CoreError { pub code: ErrorCode, pub message: String }` (`thiserror`, `Serialize`); `pub enum ErrorCode { UnknownCommand, InvalidParams, NoProject, NothingToUndo, NothingToRedo, TransactionOpen, NoTransaction, NoPath, Io, InvalidFile, FormatTooNew, NotFound }` serialized `snake_case`

- [ ] **Step 1: Write failing unit tests** in `document.rs`/`change.rs`: `recorder_set_meta_records_before_after`, `insert_update_remove_roundtrip_via_apply_backward` (apply changes Backward in reverse order → document equals original via `serde_json::to_value` comparison), `apply_forward_after_backward_restores_state`, `update_missing_entity_is_not_found`.
- [ ] **Step 2:** `cargo test -p idraft-core` → FAIL (types missing).
- [ ] **Step 3:** Implement the types above. Recorder snapshots `before` with `serde_json::to_value` before calling the closure and `after` afterwards.
- [ ] **Step 4:** `cargo test -p idraft-core` → PASS; `cargo clippy --workspace -- -D warnings` clean.
- [ ] **Step 5:** Commit `feat(core): document model with change recording`.

### Task 2: History — transactions, origins, undo/redo, dirty tracking

**Files:**
- Create: `crates/idraft-core/src/history.rs`, `crates/idraft-core/tests/history.rs`

**Interfaces:**
- Consumes: `Document`, `Change`, `Direction`, `CoreError` (Task 1)
- Produces:
  - `pub enum Origin { Human, Agent { session: String }, Plugin { id: String } }` (`#[serde(tag = "kind", rename_all = "snake_case")]`, `JsonSchema`)
  - `pub struct Transaction { pub label: String, pub origin: Origin, pub changes: Vec<Change> }`
  - `pub struct History` with `record(&mut self, label: &str, origin: Origin, changes: Vec<Change>)` (no-op for empty changes; appends to open transaction if any; clears redo), `begin(&mut self, label: &str, origin: Origin) -> Result<(), CoreError>` (`TransactionOpen` if already open), `commit(&mut self) -> Result<(), CoreError>` (`NoTransaction`; empty transaction is dropped), `rollback(&mut self, doc: &mut Document) -> Result<(), CoreError>`, `undo(&mut self, doc: &mut Document) -> Result<&Transaction, CoreError>`, `redo(...)` (both refuse with `TransactionOpen` while one is open), `can_undo/can_redo() -> bool`, `undo_label/redo_label() -> Option<&str>`, `is_dirty() -> bool`, `mark_saved(&mut self)`, `clear(&mut self)`, `transaction_open() -> bool`
  - Dirty = current position ≠ saved position (undoing back to the saved point makes it clean again).

- [ ] **Step 1: Write failing tests** `tests/history.rs`: `single_change_undo_redo`, `new_change_clears_redo`, `transaction_groups_into_one_undo_step`, `rollback_restores_document_and_records_nothing`, `undo_refused_while_transaction_open` (asserts `ErrorCode::TransactionOpen`), `begin_twice_fails`, `commit_without_begin_fails`, `dirty_tracks_saved_position` (change → dirty; mark_saved → clean; undo → dirty; redo → clean), `origin_preserved_in_transaction`. Use a helper that builds changes via `Recorder::set_meta` (name edits) since `Entity::Note` is test-only inside the crate.
- [ ] **Step 2:** `cargo test -p idraft-core --test history` → FAIL.
- [ ] **Step 3:** Implement `History`; undo applies the transaction's changes Backward in reverse order.
- [ ] **Step 4:** Tests PASS.
- [ ] **Step 5:** Commit `feat(core): transactional undo/redo history`.

### Task 3: Command registry, engine, project commands, project files

**Files:**
- Create: `crates/idraft-core/src/registry.rs`, `src/engine.rs`, `src/io.rs`, `src/commands/{mod.rs,project.rs,history.rs}`, `tests/commands.rs`, `tests/io.rs`, `tests/fixtures/{v1_minimal.idraft,newer_format.idraft,not_json.idraft,wrong_format.idraft}`

**Interfaces:**
- Consumes: Tasks 1–2
- Produces:
  - `pub enum CommandKind { Mutating, Query, History, File }`
  - `pub struct CommandInfo { pub id: &'static str, pub kind: CommandKind, pub description: &'static str /* English, used for MCP */, pub params_schema: Value, pub result_schema: Value }` (`Serialize`)
  - `pub trait Command: Send + Sync { fn info(&self) -> CommandInfo; fn run(&self, ctx: &mut Ctx, params: Value) -> Result<Value, CoreError>; }` plus a helper for typed params/results (`P: DeserializeOwned + JsonSchema`, `R: Serialize + JsonSchema`); schemas from `schemars::schema_for!`. Bad params → `InvalidParams` with serde's message.
  - `pub struct Ctx<'a>` gives commands access to the engine's document slot, path, history and a `Recorder`.
  - `pub struct Registry`: `register(Box<dyn Command>)` (panics on duplicate id), `get(&str)`, `list() -> Vec<CommandInfo>` sorted by id
  - `pub struct Engine`: `Engine::new() -> Engine` (registers all builtins), `execute(&mut self, id: &str, params: Value, origin: Origin) -> Result<ExecOutput, CoreError>`, `commands() -> Vec<CommandInfo>`, `state() -> EngineState`
  - `pub struct ExecOutput { pub result: Value, pub changed: Vec<Target> }`
  - `pub struct EngineState { pub project: Option<ProjectInfo>, pub can_undo: bool, pub can_redo: bool, pub undo_label: Option<String>, pub redo_label: Option<String>, pub transaction_open: bool }`
  - `pub struct ProjectInfo { pub id: String, pub name: String, pub path: Option<String>, pub dirty: bool, pub format_version: u32 }`
  - `io::save(doc: &Document, path: &Path) -> Result<(), CoreError>` (write `<path>.tmp` in the same dir, fsync, rename), `io::load(path: &Path) -> Result<Document, CoreError>`
  - File format: `{"format":"idraft-project","format_version":1,"meta":{...},"entities":{...}}`, pretty-printed, trailing newline. `format_version > 1` → `FormatTooNew`; wrong `format` / bad JSON → `InvalidFile`; `io::migrate(value: Value, from: u32) -> Result<Value, CoreError>` (stage 1: identity for v1; unit-tested).
- Builtin commands (params → result):
  - `project_new` `{name?: string = "Untitled"}` → `ProjectInfo`; replaces document, clears history
  - `project_open` `{path: string}` → `ProjectInfo`; on error the current project stays
  - `project_save` `{path?: string}` → `ProjectInfo`; no path and none stored → `NoPath`; success → `mark_saved`
  - `project_info` `{}` → `ProjectInfo` (`NoProject` if none)
  - `project_set_name` `{name: string}` → `ProjectInfo`; trimmed, 1–200 chars, else `InvalidParams`; Mutating, label "Rename project"
  - `undo` / `redo` `{}` → `{label: string}`
  - `begin_transaction` `{label: string}`, `commit_transaction` `{}`, `rollback_transaction` `{}` → `{}`
- Engine rule: a Mutating command's changes are recorded only if `run` returns Ok; on Err the recorder's changes are applied Backward before returning (document unchanged). Mutating/Query commands with no project → `NoProject`.

- [ ] **Step 1: Write failing tests** `tests/commands.rs`: `every_command_has_valid_schemas_and_description` (params/result schema are JSON objects, description non-empty), `registry_ids_are_snake_case_and_unique`, `unknown_command_errors`, `set_name_then_undo_redo`, `set_name_rejects_empty_and_201_chars`, `mutating_without_project_is_no_project`, `failed_command_leaves_document_unchanged`, `transaction_via_commands_is_one_undo_step`, `save_without_path_is_no_path`, `open_failure_keeps_current_project`; `tests/io.rs`: `save_load_roundtrip_unicode_name` (name `"Плата 测试 ⚡"`), `save_is_atomic_no_tmp_left`, `save_to_missing_dir_errors_and_keeps_dirty`, `newer_format_is_format_too_new`, `not_json_and_wrong_format_are_invalid_file`, `v1_fixture_loads`.
- [ ] **Step 2:** `cargo test -p idraft-core` → FAIL.
- [ ] **Step 3:** Implement registry, engine, io and commands.
- [ ] **Step 4:** `cargo test -p idraft-core` → PASS; clippy clean.
- [ ] **Step 5:** Commit `feat(core): command registry, engine and project commands`.

### Task 4: `idraft-integrity` crate

**Files:**
- Create: `crates/idraft-integrity/Cargo.toml` (deps: sha2, serde, serde_json, ureq with rustls, thiserror), `src/lib.rs`, `src/manifest.rs`, `src/check.rs`, `tests/check.rs`

**Interfaces:**
- Produces:
  - `pub const MANIFEST_BASE: &str = "https://github.com/iga-pro/IDraft/releases/download";`
  - `pub struct Manifest { pub version: String, pub files: Vec<ManifestFile> }`, `pub struct ManifestFile { pub platform: String, pub package: String /* nsis|msi|deb|rpm|appimage */, pub kind: FileKind, pub name: String, pub sha256: String /* lowercase hex */ }`, `pub enum FileKind { Binary, Package }` (`snake_case`)
  - `pub fn manifest_url(base: &str, version: &str) -> String` → `"{base}/v{version}/SHA256SUMS.json"`
  - `pub fn sha256_file(path: &Path) -> io::Result<String>`, `pub fn sha256_bytes(b: &[u8]) -> String`
  - `pub fn current_platform() -> &'static str` → `"windows-x86_64"` / `"linux-x86_64"` / `"<os>-<arch>"`
  - `pub struct SelfTarget { pub package: Option<String>, pub kind: FileKind, pub path: PathBuf }`; `pub fn self_target(bundle: Option<&str>) -> io::Result<SelfTarget>` — env `APPIMAGE` set ⇒ `(appimage, Package, $APPIMAGE)`; else `(bundle, Binary, current_exe())`
  - `#[serde(tag = "status", rename_all = "snake_case")] pub enum Verdict { Verified, Mismatch { actual: String }, UnknownVersion, Unchecked { reason: String }, Unofficial }`
  - `pub fn verify(m: &Manifest, platform: &str, target: &SelfTarget, actual: &str) -> Verdict` — candidates = entries with same platform and kind, and same package if `target.package` is Some; hash equal to any candidate ⇒ Verified; else Mismatch; manifest version ≠ requested ⇒ Mismatch
  - `pub fn fetch_manifest(url: &str, timeout: Duration) -> Result<Option<Manifest>, String>` — 404 ⇒ `Ok(None)`; network/timeout/parse error ⇒ `Err(reason)`
  - `pub fn check_self(base: &str, version: &str, official: bool, bundle: Option<&str>) -> Verdict` — `!official` ⇒ Unofficial; `Ok(None)` ⇒ UnknownVersion; `Err` ⇒ Unchecked; timeout 10 s
  - `pub fn verify_update(m: &Manifest, platform: &str, package: &str, bytes: &[u8]) -> bool` — matches a `Package` entry of that platform+package
  - `pub fn is_official_build() -> bool` → `option_env!("IDRAFT_OFFICIAL_BUILD") == Some("1")`

- [ ] **Step 1: Write failing tests** `tests/check.rs` with a local `std::net::TcpListener` HTTP responder thread: `sha256_of_known_bytes` (`"abc"` → `ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad`), `verify_match`, `verify_mismatch`, `verify_respects_package`, `verify_unknown_bundle_matches_any_binary`, `fetch_404_is_unknown_version`, `fetch_timeout_is_unchecked` (server accepts and never answers; timeout 300 ms; assert < 2 s elapsed), `fetch_garbage_is_unchecked`, `unofficial_build_skips_network`, `verify_update_accepts_only_matching_package`, `appimage_env_selects_appimage_target`.
- [ ] **Step 2:** `cargo test -p idraft-integrity` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Tests PASS; clippy clean.
- [ ] **Step 5:** Commit `feat(integrity): self-hash verification against release manifest`.

### Task 5: Desktop shell (Tauri 2 + React/Vite/Tailwind), IPC, CLI flags, selftest

**Files:**
- Create: `package.json` (root scripts: `dev`, `build`, `test`, `lint`, `tauri`), `pnpm-workspace.yaml` (`apps/*`, `e2e`), `apps/desktop/package.json`, `index.html`, `vite.config.ts`, `tsconfig.json`, `eslint.config.js`, `.prettierrc`, `src/main.tsx`, `src/app/App.tsx`, `src/styles.css`, `src/lib/ipc.ts`
- Create: `apps/desktop/src-tauri/{Cargo.toml,build.rs,tauri.conf.json,capabilities/default.json,icons/*}`, `src/main.rs`, `src/lib.rs`, `src/cli.rs`, `src/selftest.rs`, `src/ipc.rs`, `tests/selftest.rs`
- Create: `assets/icon.svg` (own simple icon: stylised PCB trace + via, IDraft colours) → `pnpm tauri icon assets/icon.svg`

**Interfaces:**
- Consumes: `Engine`, `EngineState`, `CommandInfo`, `ExecOutput`, `Origin` (Task 3); `idraft_integrity` (Task 4)
- Produces:
  - Tauri commands: `execute_command(id: String, params: Value) -> Result<Value, CoreError>` (origin `Human`), `list_commands() -> Vec<CommandInfo>`, `get_state() -> EngineState`
  - Event `"state-changed"` payload `{ state: EngineState, changed: Vec<Target> }`, emitted after every successful command
  - TS `src/lib/ipc.ts`: `executeCommand<T>(id: string, params?: object): Promise<T>`, `listCommands(): Promise<CommandInfo[]>`, `getState(): Promise<EngineState>`, `onStateChanged(cb): Promise<UnlistenFn>`; TS types mirror Rust structs
  - `cli::run_cli(args: &[String]) -> Option<i32>` — `--version` prints `IDraft <version>`; `--selftest` prints a line per check (`[ok]`/`[fail] <name>: <reason>`) and returns 0/1; `None` ⇒ start GUI. On Windows, call `AttachConsole(ATTACH_PARENT_PROCESS)` (crate `windows-sys`) before printing.
  - `selftest::run() -> Vec<CheckResult>` with `pub struct CheckResult { pub name: &'static str, pub ok: bool, pub detail: String }`; checks: `registry` (schemas valid), `translations` (every command id has `commands.<id>.title` and `.description` in all three locale files, embedded with `include_str!`), `roundtrip` (new → set_name → undo → redo → save → open in a temp dir), `self_hash` (sha256 of `self_target` computable)
- `tauri.conf.json`: identifier `ru.iga-pro.idraft`, productName `IDraft`, `mainBinaryName` `idraft`, publisher `IgaTheDev`, homepage `https://iga-pro.ru`, window 1280×800 min 960×600, bundle targets `nsis,msi,appimage,deb,rpm`, `nsis.installMode` `currentUser`, `createUpdaterArtifacts: true`, updater endpoint `https://github.com/iga-pro/IDraft/releases/latest/download/latest.json` (pubkey added in Task 13).

- [ ] **Step 1: Write failing test** `src-tauri/tests/selftest.rs`: `selftest_all_checks_pass` (every `CheckResult.ok`), `cli_version_prints_version` (`run_cli(["idraft","--version"]) == Some(0)`), `cli_no_flags_starts_gui` (`None`). Locale files need the command keys — create `apps/desktop/src/i18n/locales/{en,ru,zh-CN}.json` with `commands.*` titles/descriptions for all Task 3 commands now.
- [ ] **Step 2:** `cargo test -p idraft-desktop` → FAIL.
- [ ] **Step 3:** Implement shell, IPC, CLI, selftest; minimal `App.tsx` that lists the state (replaced in Task 7).
- [ ] **Step 4:** `cargo test --workspace` PASS; `pnpm -C apps/desktop build` PASS; `cargo build -p idraft-desktop` PASS; `target/debug/idraft --selftest` exits 0.
- [ ] **Step 5:** Commit `feat(desktop): tauri shell with command IPC, cli flags and selftest`.

### Task 6: i18n, themes, settings store

**Files:**
- Create: `apps/desktop/src/i18n/index.ts`, `src/i18n/detect.ts`, `src/i18n/i18n.test.ts`, `src/theme/theme.ts`, `src/theme/theme.test.ts`, `src/stores/settings.ts`, `src/stores/settings.test.ts`, `vitest.config.ts`
- Modify: `src/styles.css` (Tailwind 4 `@theme` tokens for light/dark via `[data-theme]`)

**Interfaces:**
- Produces:
  - `type Language = 'en' | 'ru' | 'zh-CN'`; `detectLanguage(navLangs: readonly string[]): Language` (`ru-RU`→`ru`, `zh`/`zh-Hans`/`zh-CN`/`zh-SG`→`zh-CN`, `zh-TW`/`zh-HK`/others→`en`)
  - `type ThemePref = 'light' | 'dark' | 'system'`; `resolveTheme(pref: ThemePref, systemDark: boolean): 'light' | 'dark'`; `applyTheme(t)` sets `document.documentElement.dataset.theme`
  - Zustand `useSettings`: `{ theme: ThemePref, language: Language, firstRunAcknowledged: boolean, setTheme, setLanguage, acknowledgeFirstRun }` persisted via `@tauri-apps/plugin-store` file `settings.json` (load on start; defaults `system`, detected language, `false`)
- [ ] **Step 1: Write failing tests:** `i18n.test.ts` — `all locales have identical key sets` (deep flatten en/ru/zh-CN, compare sorted key arrays, report missing keys per locale), `no empty strings`, `interpolation placeholders match across locales`; `detect` cases above; `resolveTheme` table; settings store defaults and setters (store plugin mocked at module boundary only in unit tests).
- [ ] **Step 2:** `pnpm -C apps/desktop test` → FAIL.
- [ ] **Step 3:** Implement; all UI strings live in locale files under namespaces `app.*`, `settings.*`, `project.*`, `palette.*`, `about.*`, `donate.*`, `firstRun.*`, `integrity.*`, `update.*`, `errors.<error_code>`, `commands.*`.
- [ ] **Step 4:** Tests PASS.
- [ ] **Step 5:** Commit `feat(ui): i18n (en/ru/zh-CN), themes and persisted settings`.

### Task 7: Main window — start screen, project view, status bar, shortcuts, unsaved-changes guard

**Files:**
- Create: `src/stores/project.ts`, `src/stores/project.test.ts`, `src/features/start/StartScreen.tsx`, `src/features/project/ProjectView.tsx`, `src/features/project/useProjectActions.ts`, `src/features/project/unsavedGuard.ts`, `src/features/project/unsavedGuard.test.ts`, `src/components/{TopBar,StatusBar,Dialog,Button,Toast}.tsx`, `src/features/settings/SettingsDialog.tsx`, `src/app/shortcuts.ts`, `src/app/shortcuts.test.ts`
- Modify: `src/app/App.tsx`, `src-tauri/src/lib.rs` (intercept window close request → emit `"close-requested"`; UI decides and calls `confirm_close`)

**Interfaces:**
- Consumes: `ipc.ts` (Task 5), `useSettings` (Task 6)
- Produces:
  - Zustand `useProject`: `{ state: EngineState | null, recent: string[], refresh(), run<T>(id, params?) }` — `run` shows a localized toast `errors.<code>` on `CoreError`
  - `needsDiscardConfirm(state: EngineState | null): boolean` (true iff project dirty)
  - `matchShortcut(e: KeyboardEvent-like): ShortcutAction | null` for `Ctrl/Cmd+N` new, `+O` open, `+S` save, `+Shift+S` save as, `+Z` undo, `+Shift+Z` / `+Y` redo, `+K` palette
  - Tauri command `confirm_close()` closes the window
- Project view: header with editable project name (`project_set_name`), Save, Undo/Redo buttons with labels from `undo_label`/`redo_label`; empty canvas area with localized note that schematic/board editors arrive in later stages. Status bar: app version, integrity badge (Task 10 fills it), project dirty marker. Open/Save dialogs via `@tauri-apps/plugin-dialog`, filter `*.idraft`.
- [ ] **Step 1: Write failing tests:** `needsDiscardConfirm` (null/clean/dirty), `matchShortcut` table (including that plain `z` and `Ctrl+Alt+Z` return null), project store `run` maps `CoreError.code` to `errors.<code>` key.
- [ ] **Step 2:** tests FAIL. **Step 3:** implement. **Step 4:** `pnpm -C apps/desktop test` PASS, `pnpm lint` clean, manual run under `xvfb-run pnpm tauri dev` shows the start screen.
- [ ] **Step 5:** Commit `feat(ui): start screen, project view, shortcuts and unsaved-changes guard`.

### Task 8: Command palette (Ctrl+K) with schema-driven parameter form

**Files:**
- Create: `src/features/palette/CommandPalette.tsx`, `src/features/palette/search.ts`, `src/features/palette/search.test.ts`, `src/features/palette/SchemaForm.tsx`, `src/features/palette/schemaForm.ts`, `src/features/palette/schemaForm.test.ts`

**Interfaces:**
- Consumes: `listCommands`, `useProject.run`
- Produces:
  - `searchCommands(cmds: PaletteItem[], query: string): PaletteItem[]` — case-insensitive match on translated title, description and id; title-prefix matches first
  - `fieldsFromSchema(schema: object): Field[]` with `Field = { name, type: 'string'|'integer'|'number'|'boolean'|'path', required: boolean, default?: unknown }`; a string property whose name is `path` is a `path` field (file picker); unsupported types → command shown but marked "available via MCP only"
  - `coerceParams(fields, raw: Record<string,string|boolean>): object`
- [ ] **Step 1: Failing tests:** search ranking, Cyrillic/Chinese query matching translated titles, `fieldsFromSchema` on fixtures `src/features/palette/__fixtures__/schemas.json` that copy the real schemars output of `project_set_name` and `project_save` (take it from `list_commands` in a dev run), `coerceParams` integer parsing and required-missing error.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5:** Commit `feat(ui): command palette driven by the command registry`.

### Task 9: First-run notice, About and Donate dialogs

**Files:**
- Create: `src/config/official.ts` (official URLs, donation addresses — the only place they live in the UI), `src/features/firstRun/FirstRunDialog.tsx`, `src/features/about/AboutDialog.tsx`, `src/features/donate/DonateDialog.tsx`, `src/features/donate/addresses.ts`, `src/features/donate/addresses.test.ts`

**Interfaces:**
- Produces: `OFFICIAL_SOURCES: readonly {label: string; url: string}[]`, `DONATIONS: readonly {id: 'btc'|'eth'|'ton'; address: string}[]`; `isValidBtcBech32m(a: string): boolean`, `isValidEthChecksum(a: string): boolean` (EIP-55 with `@noble/hashes/sha3` `keccak_256`), `isValidTonFriendly(a: string): boolean` (base64url → 36 bytes, CRC16-XMODEM of first 34 bytes == last 2)
- Links open with `@tauri-apps/plugin-opener` `openUrl`. QR codes via `qrcode` `toDataURL` (rendered locally). Copy via clipboard plugin with "copied" feedback. TON row shows "Toncoin · GRAM · USDT (TON)".
- First-run dialog shows when `!firstRunAcknowledged`; button "Понятно" → `acknowledgeFirstRun()`.
- [ ] **Step 1: Failing tests:** `each configured donation address passes its checksum`, plus negative cases (one char changed in each fails), `official sources are exactly the two spec URLs`.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5:** Commit `feat(ui): first-run official sources notice, about and donate dialogs`.

### Task 10: Integrity check + verified auto-update

**Files:**
- Create: `src-tauri/src/integrity.rs`, `src-tauri/src/update.rs`, `src/features/integrity/IntegrityWarning.tsx`, `src/features/integrity/countdown.ts`, `src/features/integrity/countdown.test.ts`, `src/features/update/UpdateBanner.tsx`
- Modify: `src-tauri/src/lib.rs` (register commands, start check in a background thread on startup), `src/components/StatusBar.tsx`, `src/app/App.tsx`

**Interfaces:**
- Consumes: `idraft_integrity::{check_self, fetch_manifest, verify_update, manifest_url, current_platform, is_official_build, MANIFEST_BASE}`
- Produces:
  - Tauri: `integrity_status() -> Verdict` (cached; `Unchecked{reason:"pending"}` until done), event `"integrity-checked"` with `Verdict`; bundle type from `tauri::utils::platform::bundle_type()` mapped to `nsis|msi|deb|rpm|appimage`
  - Tauri: `update_check() -> Option<UpdateInfo>` with `UpdateInfo { version: String, notes: Option<String>, can_auto_install: bool, release_url: String }` (`can_auto_install` false for deb/rpm/unknown bundle); `update_install() -> Result<(), String>`: `update.download()` (signature verified by plugin) → `fetch_manifest(manifest_url(MANIFEST_BASE, new_version), 10s)` → `verify_update(..., package, &bytes)` → only if true `update.install(bytes)` then `app.restart()`; else localized error `update.errors.hash_mismatch` / `manifest_unavailable`
  - TS `closeCountdown(startMs: number, nowMs: number): number` → seconds remaining, `7` at start, `0` at/after 7000 ms
- UI: Mismatch or UnknownVersion ⇒ `IntegrityWarning` modal (red, both official links, close disabled with countdown, not dismissable by Esc/backdrop before 7 s). Unofficial ⇒ grey "unofficial build" in status bar and About. Unchecked ⇒ grey "not checked". Updates checked only for official builds; `UpdateBanner` "Version X available — Install / Later" (or "Download" link for deb/rpm).
- [ ] **Step 1: Failing tests:** `countdown.test.ts` (0 ms→7, 6999→1, 7000→0, 9000→0); Rust `update.rs` unit test `install_refused_when_hash_mismatch` on the pure decision function `fn decide_install(manifest: Option<&Manifest>, platform, package, bytes) -> Result<(), UpdateRefusal>`; `bundle_type_mapping` test.
- [ ] **Step 2–4:** FAIL → implement → PASS; app with `IDRAFT_OFFICIAL_BUILD=1` built locally (no such release) shows the warning (manual check, screenshot for the demo).
- [ ] **Step 5:** Commit `feat: integrity warning and sha256-verified auto-update`.

### Task 11: End-to-end tests (Linux)

**Files:**
- Create: `e2e/package.json`, `e2e/wdio.conf.ts`, `e2e/specs/smoke.e2e.ts`, `e2e/README.md`
- Modify: root `package.json` (`e2e` script)

**Interfaces:**
- Consumes: built `target/debug/idraft`; stable `data-testid`s added in Tasks 7–9 (`first-run-ok`, `new-project`, `project-name`, `undo`, `redo`, `save`, `settings-open`, `theme-select`, `language-select`, `palette-input`)
- wdio + `tauri-driver` (installed via `cargo install tauri-driver --locked`, v2.x) + `WebKitWebDriver`; each run uses a fresh `XDG_CONFIG_HOME`/`XDG_DATA_HOME` temp dir; file dialogs are bypassed by driving save/open through the palette with an explicit `path` param.
- [ ] **Step 1: Write the spec:** first-run dialog visible → acknowledge; new project; rename to `Тест`; undo restores `Untitled`; redo; switch theme to dark (`html[data-theme=dark]`); switch language to `zh-CN` (a known label changes); palette `project_save` with temp path; `project_new`; palette `project_open` same path → name `Тест`.
- [ ] **Step 2:** `xvfb-run pnpm e2e` → PASS (red first if testids missing; add them).
- [ ] **Step 3:** Commit `test(e2e): linux smoke flow with tauri-driver`.

### Task 12: CI workflow

**Files:**
- Create: `.github/workflows/ci.yml`, `scripts/linux-deps.sh` (apt packages: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libxdo-dev rpm webkit2gtk-driver xvfb`)

- Jobs on push/PR, matrix `ubuntu-22.04`, `windows-latest`: checkout → Rust stable + cache (`Swatinem/rust-cache`) → pnpm + Node 22 cache → `pnpm install --frozen-lockfile` → `cargo fmt --all --check` → `cargo clippy --workspace --all-targets -- -D warnings` → `cargo test --workspace` → `pnpm lint` → `pnpm test` → `pnpm tauri build --debug --no-bundle` → `idraft --selftest`. Linux only: e2e job (`xvfb-run pnpm e2e`).
- [ ] **Step 1:** Write workflow; validate YAML with `actionlint` (download binary) locally.
- [ ] **Step 2:** Push branch; check run via `gh api repos/iga-pro/IDraft/actions/runs?branch=<branch>`; fix until green on both OSes.
- [ ] **Step 3:** Commit `ci: build, lint and test on windows and linux`.

### Task 13: Release workflow, SHA256SUMS, updater key

**Files:**
- Create: `.github/workflows/release.yml`, `scripts/make-sha256sums.mjs`, `scripts/make-sha256sums.test.mjs`, `docs/RELEASING.md`, `docs/RELEASING.ru.md`
- Modify: `apps/desktop/src-tauri/tauri.conf.json` (updater `pubkey`)

**Interfaces:**
- `make-sha256sums.mjs --version <v> --out SHA256SUMS.json --entry <platform>:<package>:<kind>:<file> ...` → manifest per Task 4 schema (name = basename), deterministic order (platform, package, kind, name).
- Release jobs on tag `v*`:
  1. `test` — reuse `ci.yml` via `workflow_call`.
  2. `build` (needs test; matrix ubuntu-22.04 / windows-latest): `tauri-apps/tauri-action@v0` with env `IDRAFT_OFFICIAL_BUILD=1`, `TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)`, `releaseDraft: true`, `tagName: v__VERSION__`; check tag == workspace version or fail.
  3. `verify` (needs build; matrix): download draft assets with `gh release download`; Windows: silent NSIS install `/S`, `msiexec /i … /qn`, run installed `idraft.exe --version` and `--selftest`, hash installed binaries; Linux: `APPIMAGE_EXTRACT_AND_RUN=1 ./IDraft*.AppImage --version/--selftest` under xvfb, `sudo apt install ./IDraft*.deb` then `idraft --selftest`, `dpkg-deb -x` / `rpm2cpio | cpio -id` to hash binaries; upload `entries-<os>.txt` artifact.
  4. `publish` (needs verify): build `SHA256SUMS.json` from both entry files + installer hashes, upload to draft release, append installer sha256 table to release notes, then `gh api -X PATCH repos/{repo}/releases/{id} -F draft=false`.
- Updater key: generate with `pnpm tauri signer generate -w <scratch>/idraft-updater.key` (with password); put pubkey into `tauri.conf.json`; set secrets via `gh api` (repo public key + sealed box) if permitted, else give the owner step-by-step instructions; hand the owner the private-key backup file. The private key never enters git.
- [ ] **Step 1: Failing test** `make-sha256sums.test.mjs` (vitest): known-content files → expected hashes, ordering, `name` is basename, bad `--entry` format exits non-zero.
- [ ] **Step 2–4:** FAIL → implement → PASS; `actionlint` clean.
- [ ] **Step 5:** Commit `ci: verified release pipeline with sha256 manifest`. Dry-run: owner approves pushing tag `v0.0.1` (ask first).

### Task 14: Documentation and stage demo

**Files:**
- Create: `README.md`, `README.ru.md`, `STATUS.md`, `STATUS.ru.md`, `docs/ARCHITECTURE.md`, `docs/ARCHITECTURE.ru.md`, `NOTICE`, `CONTRIBUTING.md`
- `README`: what IDraft is, status (stage 1), official download sources, install per OS, SmartScreen note (unsigned), integrity check explained incl. its limit and the single network request to GitHub per launch + update check, donations (three addresses), building from source, license.
- `ARCHITECTURE`: core/shell split and why (headless, MCP, macOS), command registry contract, entity store + change-based undo (approaches A/B/C and why C), origins/transactions, file format + migrations, integrity & update flow (incl. bundle-type patching), CI/release gates.
- `STATUS`: done / in progress / known issues; explicitly: `--headless` and MCP → stage 2; icon is provisional; Windows e2e not yet run (Linux only); no code signing.
- `NOTICE`: main third-party components and licenses (Tauri MIT/Apache-2.0, React MIT, etc.).
- [ ] **Step 1:** Write docs. **Step 2:** Take demo screenshots (xvfb + `import -window root`, scale 2) of start screen light/dark, project view, palette, donate, integrity warning; save to `docs/screenshots/stage1/`. **Step 3:** Full verification: `cargo fmt --check && cargo clippy --workspace --all-targets -D warnings && cargo test --workspace && pnpm lint && pnpm test && xvfb-run pnpm e2e`. **Step 4:** Commit `docs: readme, architecture, status for stage 1`; open PR to `main`.
