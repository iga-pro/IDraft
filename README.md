# IDraft

[Русская версия](README.ru.md)

**IDraft** is a simple, modern, open-source program for designing printed
circuit boards. AI agents do most of the work through a local MCP server;
people watch, edit and approve.

> **Status: stage 4 of 11, schematic and ERC.** Draw a schematic with parts
> from the KiCad libraries (23 000 symbols, 15 000 footprints, search that
> understands «resistor 10k 0603»), check it with ERC, export PDF and SVG, or
> import a KiCad schematic. AI agents (Claude Code, Claude Desktop, Cursor,
> Gemini CLI, Codex CLI and any other MCP client) do the same through the
> local MCP server, wire pins with one call and look at the sheet as a
> picture, while you watch every step and can undo it. Board, DRC, Gerber
> and 3D come in the next stages. See [STATUS.md](STATUS.md).

## Screenshots

| | |
|---|---|
| ![An agent drew an LDO and LED schematic over MCP](docs/screenshots/stage4/01-agent-ldo-light-en.png) | ![ERC panel, dark theme, Russian](docs/screenshots/stage4/02-erc-dark-ru.png) |
| ![Hierarchical sheets in the sheet tree](docs/screenshots/stage4/03-sheet-tree-en.png) | ![A KiCad schematic imported with its sub-sheet](docs/screenshots/stage4/04-import-kicad-en.png) |
| ![The PNG an agent gets from view_screenshot_2d](docs/screenshots/stage4/05-agent-screenshot.png) | |
| ![Start screen, light theme](docs/screenshots/stage1/01-start-light-en.png) | ![Command palette, dark theme, Russian](docs/screenshots/stage1/02-palette-dark-ru.png) |
| ![Project view, Chinese](docs/screenshots/stage1/03-project-zh.png) | ![Support the project](docs/screenshots/stage1/04-donate-dark-ru.png) |
| ![Warning: this copy is not genuine](docs/screenshots/stage1/05-integrity-warning-en.png) | ![Connect AI dialog](docs/screenshots/stage2/01-connect-dialog-en.png) |
| ![Agent activity panel, dark theme, Russian](docs/screenshots/stage2/02-agent-panel-dark-ru.png) | ![An agent in the middle of a step](docs/screenshots/stage2/03-agent-busy-banner-en.png) |
| ![Libraries: search for a 10k 0603 resistor](docs/screenshots/stage3/02-search-resistor-en.png) | ![Libraries: ESP32-C3, dark theme, Russian](docs/screenshots/stage3/03-esp32-dark-ru.png) |
| ![Libraries: first visit](docs/screenshots/stage3/01-libraries-empty-en.png) | ![Settings, Libraries](docs/screenshots/stage3/04-settings-libraries-en.png) |

## Connect an AI agent

1. Start IDraft and click the robot button in the top bar (**Connect AI**).
2. Pick your client. Claude Desktop and Cursor: click **Add automatically**.
   Claude Code, Gemini CLI, Codex CLI: click **Copy** and paste where the
   dialog says.
3. Restart the client and ask it: "Which IDraft tools can you use?"

Every change an agent makes appears in the window at once and is one step you
can undo with Ctrl+Z; **Undo everything agents did** in the agent panel takes
back all of them. The server listens only on `127.0.0.1` and needs a token.
Step-by-step guide, manual checks and troubleshooting:
[docs/agents/clients.md](docs/agents/clients.md). How agents should use the
tools: [docs/agents/getting-started.md](docs/agents/getting-started.md).

## Download only from official sources

- **https://iga-pro.ru/idraft**
- **https://github.com/iga-pro/IDraft** (Releases)

Copies from anywhere else may be modified. IDraft checks itself against the
official release every time it starts (see below).

## Install

| System | File | Notes |
|---|---|---|
| Windows 10/11 x64 | `IDraft-Setup-<version>.exe` | Installs for your user, no admin rights needed |
| Windows 10/11 x64 | `IDraft-<version>-x64.msi` | Installs for all users |
| Any Linux x86_64 | `IDraft-<version>-x86_64.AppImage` | `chmod +x` and run; updates itself |
| Ubuntu / Debian | `idraft_<version>_amd64.deb` | `sudo apt install ./idraft_*.deb` |
| Fedora | `idraft-<version>-1.x86_64.rpm` | `sudo dnf install ./idraft-*.rpm` |

**Windows SmartScreen.** The installers are not code-signed yet, so Windows
may say "Windows protected your PC". Click *More info → Run anyway* only if
you downloaded the file from an official source. You can also compare its
SHA-256 with the table in the release notes:
`Get-FileHash .\IDraft-Setup-<version>.exe`.

## Authenticity check and updates

Official builds check themselves on every start:

1. IDraft computes the SHA-256 of its own program file.
2. It downloads `SHA256SUMS.json` of its version from GitHub Releases.
3. If the hashes match, you see a green shield in the status bar. If there is
   no network, nothing happens and it checks again next time. **If they do not
   match**, a red warning with the official links appears on every launch.
   Its close button unlocks after 7 seconds.

Updates are installed only when you agree, and only if **both** the update
signature and its SHA-256 from the new release match.

**Honest limits.** This check catches corrupted downloads and repackaged
installers. Someone who deliberately modifies the program can also remove the
check. Only code signing (planned) protects against that, so download from
official sources.

**Network requests IDraft makes:** on start, one request for
`SHA256SUMS.json` of the running version, and one for `latest.json` (update
check), both to `github.com`. Component libraries: KiCad's official libraries
and 3D models are downloaded from `gitlab.com` only when you ask, and once
they are installed IDraft asks `gitlab.com` at most once a day whether a newer
version is out. Nothing about you or your projects is sent; there is no
telemetry.
The MCP server for AI agents listens on `127.0.0.1` only (this computer) and
can be turned off in *Settings → AI agents*.

## Support the project

IDraft is free and always will be. If it helps you:

| Currency | Network | Address |
|---|---|---|
| Bitcoin (BTC) | Bitcoin | `bc1pyycvvpd8f4d5uehaktqlmkgfsyged7ezlj3cvvf4t32lwwttcdnqhmh8n9` |
| Ethereum (ETH) | Ethereum | `0x0d6cE68A0E0a0F9De39Db67B909B2f99B0358Df7` |
| Toncoin · GRAM · USDT | TON | `UQCVmgKDi8aYhZojkTXYvy93tJDVKxQOpmbFSeBmEXxmFEwH` |

Send only on the network shown. QR codes are in the app: *Help → Support the
project*. The same window appears once after the first-launch notice and can
be closed after 2 seconds.

## Build from source

Requirements: Rust (stable), Node.js 22, pnpm 10. On Linux also run
`./scripts/linux-deps.sh`.

```sh
pnpm install
pnpm dev                       # run with hot reload
pnpm test && cargo test        # all tests
pnpm tauri build --config src-tauri/tauri.bundle.conf.json  # installers, with idraft-mcp
./target/release/idraft --selftest
```

Your own builds are marked "unofficial build" and do not check themselves or
auto-update. More: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md),
[docs/RELEASING.md](docs/RELEASING.md), [CONTRIBUTING.md](CONTRIBUTING.md).

## Security

Please report vulnerabilities privately: see [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE) © 2026 IgaTheDev · https://iga-pro.ru. Third-party components:
[NOTICE](NOTICE).
