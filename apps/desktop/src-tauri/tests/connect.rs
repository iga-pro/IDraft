use std::path::{Path, PathBuf};

use idraft_desktop::connect::{self, Client, ConnectError, Launcher, Snippet};
use serde_json::{Value, json};

const TOKEN: &str = "tok_abc-123";

fn snip(client: Client, exe: &str) -> Snippet {
    connect::snippet(client, 7777, TOKEN, &Launcher::bridge(exe))
}

#[test]
fn appimage_launcher_runs_the_image_with_mcp_stdio() {
    let l = Launcher::appimage("/home/u/Apps/IDraft.AppImage");
    let s = connect::snippet(Client::ClaudeDesktop, 7777, TOKEN, &l);
    assert_eq!(
        serde_json::from_str::<Value>(&s.text).unwrap(),
        json!({"mcpServers": {"idraft": {
            "command": "/home/u/Apps/IDraft.AppImage",
            "args": ["--mcp-stdio"]
        }}})
    );
    let s = connect::snippet(Client::CodexCli, 7777, TOKEN, &l);
    assert_eq!(
        s.text,
        "[mcp_servers.idraft]\ncommand = \"/home/u/Apps/IDraft.AppImage\"\nargs = [\"--mcp-stdio\"]\n"
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("claude_desktop_config.json");
    connect::install(Client::ClaudeDesktop, &file, 7777, TOKEN, &l).unwrap();
    assert_eq!(
        read(&file)["mcpServers"]["idraft"]["args"],
        json!(["--mcp-stdio"])
    );
}

#[test]
fn snippets_match_snapshots() {
    let s = snip(Client::ClaudeCode, "/opt/idraft/idraft-mcp");
    assert_eq!(s.kind, "command");
    assert_eq!(
        s.text,
        "claude mcp add --scope user --transport http idraft http://127.0.0.1:7777/mcp \
         --header \"Authorization: Bearer tok_abc-123\""
    );

    let s = snip(
        Client::ClaudeDesktop,
        r"C:\Program Files\IDraft\idraft-mcp.exe",
    );
    assert_eq!(s.kind, "json");
    assert_eq!(
        serde_json::from_str::<Value>(&s.text).unwrap(),
        json!({"mcpServers": {"idraft": {"command": r"C:\Program Files\IDraft\idraft-mcp.exe"}}})
    );
    assert!(
        s.text
            .contains(r#""C:\\Program Files\\IDraft\\idraft-mcp.exe""#)
    );

    let remote = json!({"mcpServers": {"idraft": {
        "url": "http://127.0.0.1:7777/mcp",
        "headers": {"Authorization": "Bearer tok_abc-123"}
    }}});
    let s = snip(Client::Cursor, "/x");
    assert_eq!(s.kind, "json");
    assert_eq!(serde_json::from_str::<Value>(&s.text).unwrap(), remote);

    let s = snip(Client::GeminiCli, "/x");
    assert_eq!(s.kind, "json");
    assert_eq!(
        serde_json::from_str::<Value>(&s.text).unwrap(),
        json!({"mcpServers": {"idraft": {
            "httpUrl": "http://127.0.0.1:7777/mcp",
            "headers": {"Authorization": "Bearer tok_abc-123"}
        }}})
    );

    let s = snip(Client::CodexCli, r"C:\Program Files\IDraft\idraft-mcp.exe");
    assert_eq!(s.kind, "toml");
    assert_eq!(
        s.text,
        "[mcp_servers.idraft]\ncommand = \"C:\\\\Program Files\\\\IDraft\\\\idraft-mcp.exe\"\n"
    );
}

#[test]
fn config_files_per_client() {
    let home = Path::new("/home/u");
    let conf = Path::new("/home/u/.config");
    let f = |c| connect::config_file_in(c, home, conf);
    assert_eq!(f(Client::ClaudeCode), None);
    assert_eq!(
        f(Client::ClaudeDesktop),
        Some(PathBuf::from(
            "/home/u/.config/Claude/claude_desktop_config.json"
        ))
    );
    assert_eq!(
        f(Client::Cursor),
        Some(PathBuf::from("/home/u/.cursor/mcp.json"))
    );
    assert_eq!(
        f(Client::GeminiCli),
        Some(PathBuf::from("/home/u/.gemini/settings.json"))
    );
    assert_eq!(
        f(Client::CodexCli),
        Some(PathBuf::from("/home/u/.codex/config.toml"))
    );
}

#[test]
fn clients_use_snake_case_names() {
    assert_eq!(
        serde_json::to_value(Client::ClaudeDesktop).unwrap(),
        "claude_desktop"
    );
    assert_eq!(
        serde_json::from_value::<Client>(json!("gemini_cli")).unwrap(),
        Client::GeminiCli
    );
}

fn install(client: Client, file: &Path) -> Result<connect::InstallReport, ConnectError> {
    connect::install(
        client,
        file,
        7777,
        TOKEN,
        &Launcher::bridge("/opt/idraft/idraft-mcp"),
    )
}

fn read(file: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

#[test]
fn install_into_missing_file_creates_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Claude").join("claude_desktop_config.json");
    let report = install(Client::ClaudeDesktop, &file).unwrap();
    assert_eq!(report.backup, None);
    assert!(!report.replaced);
    assert_eq!(
        read(&file),
        json!({"mcpServers": {"idraft": {"command": "/opt/idraft/idraft-mcp"}}})
    );
}

#[test]
fn install_keeps_other_servers_and_writes_bak() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mcp.json");
    let original = r#"{"theme":"dark","mcpServers":{"other":{"command":"x"}}}"#;
    std::fs::write(&file, original).unwrap();
    let report = install(Client::Cursor, &file).unwrap();
    let bak = report.backup.expect("backup written");
    assert_eq!(std::fs::read_to_string(&bak).unwrap(), original);
    let v = read(&file);
    assert_eq!(v["theme"], "dark");
    assert_eq!(v["mcpServers"]["other"], json!({"command": "x"}));
    assert_eq!(
        v["mcpServers"]["idraft"]["url"],
        "http://127.0.0.1:7777/mcp"
    );
    // Keys stay in the person's order.
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.find("theme").unwrap() < text.find("mcpServers").unwrap());
}

#[test]
fn install_replaces_old_idraft_entry() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mcp.json");
    std::fs::write(
        &file,
        r#"{"mcpServers":{"idraft":{"url":"http://127.0.0.1:1/mcp","headers":{"Authorization":"Bearer old"}}}}"#,
    )
    .unwrap();
    let report = install(Client::Cursor, &file).unwrap();
    assert!(report.replaced);
    assert_eq!(
        read(&file)["mcpServers"]["idraft"]["headers"]["Authorization"],
        "Bearer tok_abc-123"
    );
}

#[test]
fn install_refuses_invalid_json_and_leaves_file() {
    let dir = tempfile::tempdir().unwrap();
    for bad in ["{not json", "[1,2]", r#"{"mcpServers": 5}"#] {
        let file = dir.path().join("mcp.json");
        std::fs::write(&file, bad).unwrap();
        let err = install(Client::Cursor, &file).unwrap_err();
        assert!(
            matches!(err, ConnectError::InvalidFile(_)),
            "{bad}: {err:?}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), bad);
        assert!(!dir.path().join("mcp.json.bak").exists());
    }
}

#[test]
fn install_into_empty_file_works() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mcp.json");
    std::fs::write(&file, "  \n").unwrap();
    install(Client::Cursor, &file).unwrap();
    assert!(read(&file)["mcpServers"]["idraft"].is_object());
}

#[test]
fn install_unsupported_client() {
    let dir = tempfile::tempdir().unwrap();
    for c in [Client::ClaudeCode, Client::GeminiCli, Client::CodexCli] {
        let file = dir.path().join("x");
        assert!(matches!(install(c, &file), Err(ConnectError::Unsupported)));
        assert!(!file.exists());
    }
}
