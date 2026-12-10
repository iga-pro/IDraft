# Status

[Русская версия](STATUS.ru.md) · Plan: [IDraft-prompt.md](IDraft-prompt.md) section 9

## Stage 4: schematic and ERC (done)

**Done**
- Schematic editor in the window (the project's main view): place parts from the libraries and power symbols, wires with 90° bends, buses and bus entries, junctions (added automatically), no-connect flags, local, global and hierarchical labels, texts, hierarchical sheets. Move with attached wires, rotate, mirror, delete, copy, paste, duplicate; every edit is one undo step. Properties panel, sheet tree, Alt+click highlights a net. Key sets: Blender-like (default) or KiCad, in Settings.
- Project format version 2: the schematic lives in the `.idraft` file with copies of its symbols, so it opens without the libraries; `sch_update_symbols` updates them on request. Version 1 files open as before.
- Connectivity and netlist computed from the drawing with KiCad's rules; nets are named as KiCad names them.
- ERC with 12 rules, levels per rule, an editable pin conflict matrix and "intended" exclusions with a comment. ERC panel under the canvas with jumps to each finding; it says plainly that ERC checks connections, not intent.
- Part numbering as parts are placed, and **Number parts…** (all or unnumbered only, order, hundreds per sheet).
- Export to PDF (all or chosen sheets, colour or monochrome, page per sheet at the frame size) and SVG. PNG screenshots for agents.
- Import of KiCad 6–10 `.kicad_sch` with sub-sheets and an import report of what was left out. CI imports all 35 KiCad 10.0.8 demo projects (up to 73 sheets and 2876 parts) and every net matches the netlist KiCad itself exports.
- 40 new commands (`sch_*`, `run_erc`, `get_violations`, `explain_violation`, `erc_set_rules`, `erc_exclude`, `erc_unexclude`, `view_screenshot_2d`, `view_highlight`, `export_pdf`, `export_svg`, `import_kicad_schematic`); agents get them all as MCP tools. `sch_connect` wires two pins around the parts by itself. The [agent guide](docs/agents/getting-started.md) has a schematic section.
- Text is drawn by the core with the embedded IBM Plex Sans, so the window, PNG, SVG and PDF look the same.
- Tests: an agent draws an LDO + LED circuit over MCP (0 ERC errors, checked netlist, PNG, PDF checked by `qpdf`); a person places and wires two parts with the mouse in the real window, saves and reopens. Release budgets in CI: connectivity of 3000 wires ≈5 ms (limit 20 ms), scene of 500 parts ≈10 ms (limit 200 ms), ERC of 2000 parts ≈35 ms (limit 1 s), PNG of a 500-part sheet ≈80 ms (limit 2 s).
- Found and fixed while finishing the stage: the canvas did not draw in the installed app (Pixi needs `eval`, which the window forbids; now loaded with Pixi's replacement module); library indexes made by an older reader are now read again (they kept serving symbols without text alignment).

**Not done yet / known issues**
- Rotating or mirroring a part leaves its wires in place (moving drags them).
- The grid is fixed at 1.27 mm (KiCad parts put their pins on it).
- Frame rate on big sheets is reported, not gated: zooming a 500-part / 3000-wire sheet runs at about 11 frames/s on the CI machine's software rendering; a real GPU is faster.
- Chinese text needs a system font with Chinese characters (Windows has one; on Linux install Noto CJK); without it the characters are boxes.
- PDF and SVG use the light theme; text in PDF is outlines, so it cannot be searched or copied.
- Import: KiCad's ERC exclusions (kept in `.kicad_pro`) are not imported; sheet-local power symbols (KiCad 10) become global, with a warning; vertical text alignment is ignored.
- The pin conflict matrix follows KiCad's default as known to IDraft; a cell may differ from KiCad 10. It is editable.
- Wires made by `sch_connect` can take long ways round; a person may want to tidy them.
- A project just imported from KiCad shows "Not saved yet" until it is saved; closing does not ask, since the KiCad files are still there.
- End-to-end UI tests run on Linux only.

## Stage 3: component libraries (done)

**Done**
- KiCad 6–10 symbols (`.kicad_sym`, including KiCad 10 `.kicad_symdir` folders) and footprints (`.kicad_mod` in `.pretty`) are read by the new crate `idraft-kicad`, with preview drawings for every unit and body style.
- Library index in the new crate `idraft-library`: SQLite with full-text search, kept in the app data folder; a broken index is set aside and rebuilt.
- Where parts come from (nothing is bundled): **Download the official KiCad libraries** (10.0.8 from GitLab, ≈24 MB, indexed straight from the archives), **Use the installed KiCad** when one is found, **Add a folder**. Folders are re-indexed at start when their files changed; a daily check offers newer 10.0.x official libraries.
- Search by name, description, keywords and package, with parameters: «резистор 10к 0603», `4k7`, `0,1мкФ`, `3V3`, `SOT-23-5`, part names in Russian, English and Chinese. A query with a part, value and package returns a ready pair (symbol + footprint with the same number of pads + value).
- 3D models are downloaded one at a time, when asked for, into the app data folder (they are shown from stage 8).
- Ten `library_*` commands in the registry, so the palette and AI agents get them all: list, install official, add folder, refresh, remove, job status, search, symbol, footprint, fetch 3D model. They work without an open project and are not undo steps. `idraft --selftest` checks the libraries.
- Window: **Libraries** in the side rail (works without a project): search with filters, a list that stays fast with thousands of results, a card with the symbol on a schematic sheet and the footprint on a small board side by side, properties, pins, datasheet link, 3D model button. Settings → Libraries: sources, counts, refresh, remove, add, license, 3D models folder. Job progress in the status bar.
- Acceptance on the real KiCad 10.0.8 libraries (CI, Linux): 22 911 symbols and 15 468 footprints, none skipped; the reference board's parts (USB-C, LDO 3.3 V, ESP32-C3, LED 0603, button, resistor 10k 0603) in the top 5. Measured: indexing 10 s (limit 60 s), search p95 18 ms (limit 50 ms), index 95 MB (limit 200 MB).
- KiCad library license and attribution in the empty state, in Settings and in `NOTICE`.

**Not done yet / known issues**
- Import and view only: editing symbols and footprints comes later, as agreed. KiCad 5 and other programs' formats are not read.
- 3D models are downloaded but not shown until the 3D view (stage 8).
- Online catalogs with prices and stock (LCSC/JLCPCB): stages 6–7, with the manufacturer profiles.
- The library filter offers the libraries found by the current search, not every library.
- Footprint previews leave out texts (KiCad's `REF**` placeholders).
- The archives' SHA-256 is not pinned (GitLab builds them on the fly); their content is checked by the exact counts.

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

## Next: stage 5, board
Board outline and layers, placing the schematic's parts with ratsnest, manual routing, vias and copper zones.
