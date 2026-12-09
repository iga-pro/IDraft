# Status

[Русская версия](STATUS.ru.md) · Plan: [IDraft-prompt.md](IDraft-prompt.md) section 9

## Stage 1: skeleton (done, waiting for the first release)

**Done**
- Monorepo: Cargo workspace (`idraft-core`, `idraft-integrity`, `idraft-desktop`) and pnpm workspace (desktop UI, e2e).
- Core without Tauri: entity-store document, command registry with JSON schemas, change-based undo/redo, transactions with origin (human/agent/plugin), dirty tracking, atomic `.idraft` files with format version and migrations.
- Commands: `project_new`, `project_open`, `project_save`, `project_info`, `project_set_name`, `undo`, `redo`, `begin_transaction`, `commit_transaction`, `rollback_transaction`.
- Desktop app (Tauri 2): start screen with recent projects, project view, rename, save/save as, undo/redo with step names, "save changes?" guard on new/open/close, status bar, command palette (Ctrl+K) generated from the registry, settings (theme light/dark/system, language), keyboard shortcuts that work in any layout.
- Three languages (en, ru, zh-CN) with completeness tests.
- First-run "official sources" notice, About, Support the project (BTC/ETH/TON with locally generated QR codes; addresses checked by checksum tests).
- Authenticity check against `SHA256SUMS.json` with the red 7-second warning; auto-update that requires both signature and SHA-256.
- `idraft --version`, `idraft --selftest`.
- CI on Windows and Linux: format, lint, unit tests, build, self-test, Linux e2e through tauri-driver.
- Release workflow: signed installers (NSIS `.exe`, `.msi`, `.AppImage`, `.deb`, `.rpm`), install-and-self-test of every package, `SHA256SUMS.json`, `latest.json`, publish only when green.

**Not done yet / known issues**
- No release published yet. Needs: public repository, updater key in repository secrets, then tag `v0.0.1` (see [docs/RELEASING.md](docs/RELEASING.md)). While the repository is private the release workflow refuses to publish, because users could not verify the build.
- `--headless` and the MCP server: stage 2.
- The app icon is provisional.
- End-to-end UI tests run on Linux only; Windows is covered by unit tests, build, self-test and installer smoke tests in the release workflow.
- Installers are not code-signed (Windows SmartScreen warning). The SHA-256 check is not a replacement for signing; see README.
- The release workflow has not run yet. It runs for real on the first tag.

## Next: stage 2, MCP foundation
HTTP + stdio transports, tools generated from the registry, "Connect to Claude" button, `project_*` tools, screenshots.
