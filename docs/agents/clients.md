# Connecting AI clients to IDraft

[Русская версия](clients.ru.md) · For agents: [getting-started.md](getting-started.md)

IDraft runs a local MCP server. Any MCP client can use it; this page covers the
five that the **Connect AI** dialog sets up for you. Open it with the robot
button in the top bar or from the command palette (Ctrl+K → "Connect AI").

![Connect AI dialog](../screenshots/stage2/01-connect-dialog-en.png)

## How it works

- The server listens on `http://127.0.0.1:7777/mcp` (only this computer).
  Every request needs `Authorization: Bearer <token>`; requests from web pages
  of other sites are refused. Port and token are in *Settings → AI agents*.
- **Clients that speak HTTP** (Claude Code, Cursor, Gemini CLI) connect to
  that address with the token.
- **Clients that start a program** (Claude Desktop, Codex CLI) run
  `idraft-mcp`, installed next to IDraft. It reads the current port and token
  itself, so it keeps working after you change them. If IDraft is not running,
  `idraft-mcp` starts it without a window (`idraft --headless`), which exits
  after 10 minutes without requests. When you open the IDraft window, it
  takes the project over from that background IDraft, with the agent's
  undo steps, so you see the agent's work and can undo it.
- **AppImage.** An AppImage is mounted at a new folder every time it starts,
  so the dialog uses the image file itself: `"command": "/path/IDraft.AppImage",
  "args": ["--mcp-stdio"]`. If you move or rename the AppImage, open the dialog
  again and repeat the setup.
- **The token is a password.** The settings the dialog shows contain it; do not
  share them. *Settings → AI agents → Make a new token* disconnects every client;
  then copy the settings again for the HTTP clients. Claude Desktop and Codex
  CLI pick up the new token (and a new port) by themselves.

## Claude Code

1. In the dialog, open **Claude Code** and click **Copy**.
2. Paste the command into a terminal:
   ```sh
   claude mcp add --scope user --transport http idraft http://127.0.0.1:7777/mcp \
     --header "Authorization: Bearer <token>"
   ```
   `--scope user` makes IDraft available in every folder.
3. Restart Claude Code and run `/mcp`: `idraft` must be listed as connected.
4. Ask: "Which IDraft tools can you use?"

## Claude Desktop

1. In the dialog, open **Claude Desktop** and click **Add automatically**.
   IDraft adds `mcpServers.idraft` to `claude_desktop_config.json`, keeps every
   other server and saves the old file as `claude_desktop_config.json.bak`.
   If the file is not valid JSON, IDraft changes nothing and says why.
   - Windows: `%APPDATA%\Claude\claude_desktop_config.json`
   - Linux: `~/.config/Claude/claude_desktop_config.json`
2. Quit Claude Desktop completely (also from the tray) and start it again.
3. Ask: "Which IDraft tools can you use?"

## Cursor

1. In the dialog, open **Cursor** and click **Add automatically**. IDraft edits
   `~/.cursor/mcp.json` the same careful way (`url` + `headers`, `.bak` copy).
2. In Cursor open *Settings → MCP*: `idraft` must be green. Toggle it off and on
   if Cursor was open while the file changed.
3. In the agent chat ask: "Which IDraft tools can you use?"

## Gemini CLI

1. In the dialog, open **Gemini CLI**, click **Copy** and merge the snippet into
   `~/.gemini/settings.json` (keep your other `mcpServers`):
   ```json
   { "mcpServers": { "idraft": {
       "httpUrl": "http://127.0.0.1:7777/mcp",
       "headers": { "Authorization": "Bearer <token>" } } } }
   ```
2. Start `gemini` and run `/mcp`: `idraft` must be listed with its tools.

## Codex CLI

1. In the dialog, open **Codex CLI**, click **Copy** and add the snippet to
   `~/.codex/config.toml`:
   ```toml
   [mcp_servers.idraft]
   command = "C:\\Users\\you\\AppData\\Local\\IDraft\\idraft-mcp.exe"
   ```
2. Start `codex` and run `/mcp`: `idraft` must be listed with its tools.

## Checking that it works

While an agent is connected, the status bar shows it; click it to see every
call the agent made, newest first. Each change is one step you can undo with
Ctrl+Z, and **Undo everything agents did** in the agent panel undoes them all
as one step. If you edited the same things after the agent, IDraft lists them
and keeps your edits.

![Status bar states: off, port in use, connected, working](../screenshots/stage2/04-agent-indicator-states-en.png)

| Status bar | Meaning | What to do |
|---|---|---|
| AI agents are off | MCP is turned off | *Settings → AI agents → Let AI agents use IDraft (MCP)* |
| MCP: port 7777 is in use | Another program uses the port | Pick another port in *Settings → AI agents*, then set up HTTP clients again |
| No agent connected | Server is ready, nobody called yet | Check the client's settings and restart it |
| Connected: *client* | A client called in the last 2 minutes | — |
| *client* is working… | A call is running or a grouped step is open | Wait, or **Abort** in the banner above the canvas |

### Manual check (clients CI cannot run)

CI runs a real MCP client (the official Rust SDK), the MCP Inspector and a
stdio round trip through `idraft-mcp` and `idraft --mcp-stdio`. Gemini CLI,
Codex CLI, Cursor and Claude Desktop need your accounts or a desktop, so
please check them by hand after installing a new version:

1. Start IDraft and set up the client as above.
2. Ask the agent: *"Create a new IDraft project named Test board, then rename it
   to Test board 2."*
3. Expected in IDraft: the title changes to "Test board", then
   "Test board 2"; the agent panel lists `project_new` and `project_set_name`
   from your client; Ctrl+Z restores "Test board".
4. Ask: *"Group two renames into one step called Rename twice."* Expected: one
   undo step "Agent (*client*): Rename twice".
5. For stdio clients, also close IDraft and ask again: the client starts IDraft
   in the background and the call succeeds.

If a step fails, note the client's version and the message it shows, and open
an issue at https://github.com/iga-pro/IDraft/issues.

## Troubleshooting

- **401 Unauthorized**: the token changed. Copy the settings again (HTTP
  clients).
- **The client cannot connect to 127.0.0.1:7777**: IDraft is not running (HTTP
  clients do not start it), MCP is off, or the port differs. Check the status
  bar.
- **"IDraft is not installed next to idraft-mcp"**: the stdio client points at
  an old path. Open the dialog and repeat the setup.
- **Agent gets `unsaved_changes`**: it tried to open or create a project while
  yours has unsaved changes. Save, or tell the agent it may continue after
  you saved.
- **Agent gets `busy`**: another agent has a grouped step open. It finishes on
  commit, on **Abort**, or by itself after 5 minutes without requests.
