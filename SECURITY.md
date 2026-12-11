# Security policy

[Русская версия](SECURITY.ru.md)

## Reporting a vulnerability

Please report security problems **privately**, not in a public issue:
on GitHub, open the repository's **Security** tab and choose **Report a
vulnerability**. Only the maintainer sees the report.

Please include:

- the IDraft version (`idraft --version`) and your operating system;
- what an attacker can do, and what they need first (a file you open, a
  program on the same computer, a network position);
- steps to reproduce, or a small file that shows it.

You will get an answer in the report. Once a fix is released, the report is
published with credit to you, unless you ask to stay anonymous.

## Supported versions

IDraft is in early development (0.x). Fixes go into the newest release only;
update to it before reporting.

## What counts

Examples of what we want to hear about:

- **The MCP server for AI agents.** It listens on `127.0.0.1` only (default
  port 7777) and needs the token from `mcp.json` in the app data folder. A way
  to call it without the token, from another computer, or from a web page in
  a browser is a vulnerability.
- **Opening files.** A `.idraft` project, a KiCad file (`.kicad_sch`,
  `.kicad_sym`, `.kicad_mod`) or a library folder that crashes IDraft, hangs
  it, or makes it read or write files outside what you opened.
- **Updates and downloads.** Getting IDraft to install an update that is not
  signed with the project's key, or to use a library download that did not
  come from where it should.

## Known limits

These are known and documented; reports about them are welcome only if you
see a way around the limit itself:

- **The authenticity check** (SHA-256 against the GitHub release) catches
  damaged downloads and repackaged installers. Someone who deliberately
  modifies the program can remove the check. Only code signing protects
  against that, and Windows and macOS builds are not code-signed yet.
- **A connected AI agent acts with your rights.** An agent that has the token
  can save and export to any path it names, like a program you run. Connect
  only agents you trust, and turn the server off in *Settings → AI agents*
  when you do not use it.
- **macOS test builds** are unsigned and not notarized; they are for testing,
  not distribution (see [docs/MACOS.md](docs/MACOS.md)).
