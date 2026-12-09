# Status

[Русская версия](STATUS.ru.md) · Plan: [IDraft-prompt.md](IDraft-prompt.md) section 9

## Stage 2: MCP foundation (done)

**Done**
- MCP server (crate `idraft-mcp-server`, official Rust SDK `rmcp`) on `http://127.0.0.1:7777/mcp`: bearer token, `Origin` check against DNS rebinding, port and token in Settings. Tools are generated from the command registry (same names, descriptions and JSON schemas as the palette), with MCP annotations and structured results.
- New tools: `agent_changes_summary`, `agent_changes_revert`. Resources: `idraft://project/state` and `idraft://docs/getting-started-for-agents`.
- Agent sessions: every client's steps are labelled "Agent (*client*): *step*"; grouped steps belong to one session (`busy` for others), an abandoned one rolls back after 5 minutes; agents cannot replace a project with unsaved changes (`unsaved_changes`).
- Window and agents share one engine: agent edits appear live. Status-bar indicator (off / port in use / idle / connected / working), agent panel with the last 200 calls, "Undo everything agents did" with a conflict list, "agent is in the middle of a step" banner with Abort.
- "Connect AI" dialog for Claude Code, Claude Desktop, Cursor, Gemini CLI and Codex CLI; Claude Desktop and Cursor settings are added automatically with a `.bak` copy. Settings → AI agents: on/off, port, token.
- `idraft --headless [--idle-exit <secs>]`, `idraft --mcp-stdio`, and the `idraft-mcp` stdio bridge, installed with every package; it starts IDraft in the background when needed and follows token and port changes. AppImage installs point clients at the image itself. One running IDraft at a time (a second launch focuses the window); the window takes the project and its undo history over from a background IDraft.
- Release: `idraft-mcp` hashes in `SHA256SUMS.json` and in the self check; every installer is checked with an MCP round trip. CI: MCP Inspector, stdio smoke on Windows and Linux, e2e with a live agent.
- Contract of the future agent-vision tools, including a 3D screenshot from a camera angle the agent chooses: [design §9](docs/superpowers/specs/2026-12-09-stage2-mcp-design.md).
- Guides: [connecting clients](docs/agents/clients.md), [for agents](docs/agents/getting-started.md).

**Not done yet / known issues**
- Gemini CLI, Codex CLI, Cursor and Claude Desktop need accounts or a desktop and are not run in CI; their settings are covered by snapshot tests and a [manual check](docs/agents/clients.md#manual-check-clients-ci-cannot-run).
- Access from other computers on the network (LAN): later, as agreed.
- Change notifications for `idraft://project/state`: with the editors (MCP `2026-07-28` changed subscriptions; every tool result already returns the new state).
- `view_screenshot_2d` comes with the editors (stage 4), `view_screenshot_3d` with the 3D view (stage 8).
- The first release still waits for a public repository and the updater key in the repository secrets (see stage 1).
- When the window takes over a background IDraft, the agent panel starts empty (the undo history does move).
- Adding a client's settings twice keeps only the latest `.bak` copy.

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
- The app icon is provisional.
- End-to-end UI tests run on Linux only; Windows is covered by unit tests, build, self-test and installer smoke tests in the release workflow.
- Installers are not code-signed (Windows SmartScreen warning). The SHA-256 check is not a replacement for signing; see README.
- The release workflow has not run yet. It runs for real on the first tag.

## Next: stage 3, libraries
KiCad symbol and footprint import (`.kicad_sym`, `.kicad_mod`), 3D models, search; library licenses in `NOTICE`.
