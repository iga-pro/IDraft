# IDraft

[Русская версия](README.ru.md)

**IDraft** is a simple, modern, open-source program for designing printed
circuit boards. AI agents do most of the work through a local MCP server;
people watch, edit and approve.

> **Status: stage 1 of 11, the skeleton.** The app installs and runs.
> You can create, rename, save and open projects and undo any step. There is
> a command palette, light/dark themes and English/Russian/Chinese. Schematic,
> board, 3D and the MCP server come in the next stages. See [STATUS.md](STATUS.md).

## Screenshots

| | |
|---|---|
| ![Start screen, light theme](docs/screenshots/stage1/01-start-light-en.png) | ![Command palette, dark theme, Russian](docs/screenshots/stage1/02-palette-dark-ru.png) |
| ![Project view, Chinese](docs/screenshots/stage1/03-project-zh.png) | ![Support the project](docs/screenshots/stage1/04-donate-dark-ru.png) |
| ![Warning: this copy is not genuine](docs/screenshots/stage1/05-integrity-warning-en.png) | |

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
check), both to `github.com`. Nothing else is sent; there is no telemetry.

## Support the project

IDraft is free and always will be. If it helps you:

| Currency | Network | Address |
|---|---|---|
| Bitcoin (BTC) | Bitcoin | `bc1pyycvvpd8f4d5uehaktqlmkgfsyged7ezlj3cvvf4t32lwwttcdnqhmh8n9` |
| Ethereum (ETH) | Ethereum | `0x0d6cE68A0E0a0F9De39Db67B909B2f99B0358Df7` |
| Toncoin · GRAM · USDT | TON | `UQCVmgKDi8aYhZojkTXYvy93tJDVKxQOpmbFSeBmEXxmFEwH` |

Send only on the network shown. QR codes are in the app: *Help → Support the
project*.

## Build from source

Requirements: Rust (stable), Node.js 22, pnpm 10. On Linux also run
`./scripts/linux-deps.sh`.

```sh
pnpm install
pnpm dev                       # run with hot reload
pnpm test && cargo test        # all tests
pnpm tauri build               # installers for your OS
./target/release/idraft --selftest
```

Your own builds are marked "unofficial build" and do not check themselves or
auto-update. More: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md),
[docs/RELEASING.md](docs/RELEASING.md), [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE) © 2026 IgaTheDev · https://iga-pro.ru. Third-party components:
[NOTICE](NOTICE).
