//! Connection settings for MCP clients, and writing them into the config
//! files of clients that keep MCP servers in JSON (Claude Desktop, Cursor).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Client {
    ClaudeCode,
    ClaudeDesktop,
    Cursor,
    GeminiCli,
    CodexCli,
}

impl Client {
    pub const ALL: [Client; 5] = [
        Client::ClaudeCode,
        Client::ClaudeDesktop,
        Client::Cursor,
        Client::GeminiCli,
        Client::CodexCli,
    ];

    /// Clients whose config IDraft may write itself (after the person agrees).
    pub fn installable(self) -> bool {
        matches!(self, Client::ClaudeDesktop | Client::Cursor)
    }
}

/// What the "Connect AI" dialog shows for one client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snippet {
    /// `command`, `json` or `toml`.
    pub kind: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstallReport {
    pub file: PathBuf,
    /// Copy of the file as it was, if there was one.
    pub backup: Option<PathBuf>,
    /// An `idraft` entry was there before and was replaced.
    pub replaced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(tag = "code", content = "message", rename_all = "snake_case")]
pub enum ConnectError {
    #[error("this client is set up by copying its settings")]
    Unsupported,
    #[error("the file is not a JSON object with an mcpServers object: {0}")]
    InvalidFile(String),
    #[error("{0}")]
    Io(String),
}

/// The command a client that starts its MCP server runs to reach IDraft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launcher {
    pub command: PathBuf,
    pub args: Vec<String>,
}

impl Launcher {
    /// The `idraft-mcp` bridge installed next to IDraft.
    pub fn bridge(path: impl Into<PathBuf>) -> Self {
        Self {
            command: path.into(),
            args: Vec::new(),
        }
    }

    /// An AppImage: its mount path changes on every launch, so clients run
    /// the image itself as `<image> --mcp-stdio`.
    pub fn appimage(image: impl Into<PathBuf>) -> Self {
        Self {
            command: image.into(),
            args: vec!["--mcp-stdio".into()],
        }
    }

    /// The launcher for this installation.
    pub fn current() -> Self {
        match idraft_mcp_server::current_appimage() {
            Some(image) => Self::appimage(image),
            None => Self::bridge(idraft_mcp_path()),
        }
    }

    fn command_str(&self) -> String {
        self.command.to_string_lossy().into_owned()
    }
}

fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/mcp")
}

fn entry(client: Client, port: u16, token: &str, launcher: &Launcher) -> Value {
    let bearer = format!("Bearer {token}");
    match client {
        Client::ClaudeDesktop | Client::CodexCli | Client::ClaudeCode => {
            let mut e = json!({ "command": launcher.command_str() });
            if !launcher.args.is_empty() {
                e["args"] = json!(launcher.args);
            }
            e
        }
        Client::Cursor => json!({ "url": url(port), "headers": { "Authorization": bearer } }),
        Client::GeminiCli => {
            json!({ "httpUrl": url(port), "headers": { "Authorization": bearer } })
        }
    }
}

/// The settings to copy for `client`. Claude Desktop and Codex start the
/// `idraft-mcp` bridge (it always reads the current port and token); the
/// others talk HTTP directly with the token.
pub fn snippet(client: Client, port: u16, token: &str, launcher: &Launcher) -> Snippet {
    match client {
        Client::ClaudeCode => Snippet {
            kind: "command",
            text: format!(
                "claude mcp add --scope user --transport http idraft {} \
                 --header \"Authorization: Bearer {token}\"",
                url(port)
            ),
        },
        Client::CodexCli => Snippet {
            kind: "toml",
            // JSON strings and arrays of strings are valid TOML values.
            text: {
                let mut t = format!(
                    "[mcp_servers.idraft]\ncommand = {}\n",
                    Value::String(launcher.command_str())
                );
                if !launcher.args.is_empty() {
                    t.push_str(&format!("args = {}\n", json!(launcher.args)));
                }
                t
            },
        },
        _ => Snippet {
            kind: "json",
            text: pretty(
                &json!({ "mcpServers": { "idraft": entry(client, port, token, launcher) } }),
            ),
        },
    }
}

fn pretty(v: &Value) -> String {
    let mut s = serde_json::to_string_pretty(v).expect("JSON values serialize");
    s.push('\n');
    s
}

/// Where `client` keeps its MCP servers, given the home and OS config dirs.
pub fn config_file_in(client: Client, home: &Path, config_dir: &Path) -> Option<PathBuf> {
    match client {
        Client::ClaudeCode => None,
        Client::ClaudeDesktop => Some(config_dir.join("Claude").join("claude_desktop_config.json")),
        Client::Cursor => Some(home.join(".cursor").join("mcp.json")),
        Client::GeminiCli => Some(home.join(".gemini").join("settings.json")),
        Client::CodexCli => Some(home.join(".codex").join("config.toml")),
    }
}

/// [`config_file_in`] for this computer.
pub fn config_file(client: Client) -> Option<PathBuf> {
    config_file_in(client, &dirs::home_dir()?, &dirs::config_dir()?)
}

/// `idraft-mcp` next to this program.
fn idraft_mcp_path() -> PathBuf {
    let name = format!("idraft-mcp{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(&name)))
        .unwrap_or_else(|| name.into())
}

fn io(e: std::io::Error) -> ConnectError {
    ConnectError::Io(e.to_string())
}

/// Sets `mcpServers.idraft` in `file`, keeping everything else. The old
/// file is copied to `<file>.bak` first; a file that is not a JSON object
/// is left untouched.
pub fn install(
    client: Client,
    file: &Path,
    port: u16,
    token: &str,
    launcher: &Launcher,
) -> Result<InstallReport, ConnectError> {
    if !client.installable() {
        return Err(ConnectError::Unsupported);
    }
    let original = match fs::read_to_string(file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(io(e)),
    };
    let mut root = match original.as_deref().map(str::trim) {
        None | Some("") => Map::new(),
        Some(text) => match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(map)) => map,
            Ok(_) => return Err(ConnectError::InvalidFile("not a JSON object".into())),
            Err(e) => return Err(ConnectError::InvalidFile(e.to_string())),
        },
    };
    let servers = root
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(servers) = servers else {
        return Err(ConnectError::InvalidFile(
            "mcpServers is not an object".into(),
        ));
    };
    let replaced = servers
        .insert("idraft".into(), entry(client, port, token, launcher))
        .is_some();

    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    let backup = match &original {
        Some(text) => {
            let bak = PathBuf::from(format!("{}.bak", file.display()));
            fs::write(&bak, text).map_err(io)?;
            Some(bak)
        }
        None => None,
    };
    let tmp = PathBuf::from(format!("{}.idraft-tmp", file.display()));
    fs::write(&tmp, pretty(&Value::Object(root))).map_err(io)?;
    fs::rename(&tmp, file).map_err(io)?;
    Ok(InstallReport {
        file: file.to_path_buf(),
        backup,
        replaced,
    })
}
