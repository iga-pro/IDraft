# Releasing IDraft

[Русская версия](RELEASING.ru.md)

A release is built, installed, self-tested and published by
`.github/workflows/release.yml` when a tag `v<version>` is pushed. Nothing is
published unless every step is green.

## One-time setup

1. **Make the repository public.** The app checks itself against
   `SHA256SUMS.json` and looks for updates in `latest.json` of the GitHub
   release. In a private repository GitHub answers 404 to users, so every
   official build would show the red "not genuine" warning. The workflow
   refuses to release from a private repository for this reason.
2. **Updater signing key.** Update packages are signed with a minisign key.
   The public key is in `apps/desktop/src-tauri/tauri.conf.json`
   (`plugins.updater.pubkey`). The private key and its password are **never**
   committed. Add them as repository secrets
   (*Settings → Secrets and variables → Actions → New repository secret*):
   - `TAURI_SIGNING_PRIVATE_KEY`: the whole content of `idraft-updater.key`;
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password.

   Keep a backup of both in a password manager. **If the key is lost, installed
   copies can no longer update automatically:** users would have to download
   the next version by hand.

   To create a new key pair (only if there is no key yet or it was lost):
   `pnpm tauri signer generate -w idraft-updater.key`, then put the content
   of `idraft-updater.key.pub` into `plugins.updater.pubkey`.

## Every release

1. Set the same version in `Cargo.toml` (`[workspace.package] version`) and
   `apps/desktop/package.json` (`tauri.conf.json` reads the latter). Commit.
2. Push a tag: `git tag v0.0.2 && git push origin v0.0.2`.
3. Watch *Actions → Release*. The jobs are:
   - **preflight**: the repository is public;
   - **test**: the whole CI (lint, unit tests, e2e) on Windows and Linux;
   - **build**: signed installers with `IDRAFT_OFFICIAL_BUILD=1`; the tag must
     match the version;
   - **verify-windows / verify-linux**: install every package (NSIS, MSI,
     `.deb`), extract the `.rpm`, run `idraft --version` and
     `idraft --selftest`, hash the installed binaries and the packages;
   - **publish**: build `SHA256SUMS.json` and `latest.json`, create the
     release with a SHA-256 table in its notes, then make it public.
4. If something fails, nothing was published. Fix it, delete the tag
   (`git push origin :refs/tags/v0.0.2 && git tag -d v0.0.2`) and tag again.

## Release files

| File | What it is |
|---|---|
| `IDraft-Setup-<v>.exe` | Windows installer (per user, no admin rights) |
| `IDraft-<v>-x64.msi` | Windows installer (per machine) |
| `IDraft-<v>-x86_64.AppImage` | Linux, runs anywhere, updates itself |
| `idraft_<v>_amd64.deb` | Ubuntu / Debian |
| `idraft-<v>-1.x86_64.rpm` | Fedora |
| `*.sig` | updater signatures |
| `SHA256SUMS.json` | hashes of every package and installed binary |
| `latest.json` | update feed for installed apps |

Anyone can check a download by hand: `sha256sum <file>` (Linux) or
`Get-FileHash <file>` (Windows PowerShell), and compare with the table in the
release notes.
