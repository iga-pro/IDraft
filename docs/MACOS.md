# IDraft on a Mac (Apple Silicon): test builds

[Русская версия](MACOS.ru.md)

macOS is not an official platform yet. The workflow **macOS test build**
(`.github/workflows/macos.yml`) builds an IDraft `.dmg` for Apple Silicon
Macs (M1 and newer, macOS 12 or later) and keeps it as an artifact of the run
for 14 days. Nothing is published. A build runs when a pushed commit's
message contains `[mac]`, or by hand from the Actions tab.

The build is not signed with an Apple Developer ID and not notarized, so
macOS asks once before the first start. It is marked unofficial: the window
says "Unofficial build" and the authenticity check is off.

## Install

1. Open the run in **Actions → macOS test build**, download
   **IDraft-macos-arm64** at the bottom of the page and unzip it. Optionally
   check it: `shasum -a 256 -c IDraft-*.dmg.sha256`.
2. Open the `.dmg` and drag **IDraft** to **Applications**.
3. Start IDraft from Applications. macOS says it cannot check the developer:
   click **Done**, open **System Settings → Privacy & Security**, scroll to
   "IDraft was blocked" and click **Open Anyway**, then confirm.

   macOS then asks for Touch ID or your password. Until you answer, the
   Dock icon bounces and nothing opens, even from Terminal; the request can
   hide behind other windows.

   Or, in Terminal, once: `xattr -dr com.apple.quarantine /Applications/IDraft.app`

## AI agents

**Connect AI** works as on other systems. The bridge for clients is inside
the app: `/Applications/IDraft.app/Contents/MacOS/idraft-mcp`. Claude
Desktop's settings are in `~/Library/Application Support/Claude/`.

## Known limits

- No automatic updates: download a newer build the same way.
- The macOS build gets its own checks in that workflow (install from the
  `.dmg`, `--version`, `--selftest`, an MCP round trip, the Rust tests); the
  window's end-to-end tests run on Linux only.
