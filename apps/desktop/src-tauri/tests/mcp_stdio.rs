//! `idraft --mcp-stdio`: the stdio bridge built into the app, which AppImage
//! installs point MCP clients at.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use idraft_mcp_server::McpConfig;
use rmcp::ServiceExt;
use rmcp::model::{ClientCapabilities, ClientConfig, Implementation};
use rmcp::transport::{ConfigureCommandExt, TokioChildProcess};

fn idraft() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_idraft"))
}

fn data_dir() -> (tempfile::TempDir, u16) {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let dir = tempfile::tempdir().unwrap();
    McpConfig {
        enabled: true,
        port,
        token: McpConfig::new_token(),
    }
    .save(dir.path())
    .unwrap();
    (dir, port)
}

fn listening(port: u16) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_stdio_starts_headless_and_serves_tools() {
    let (dir, port) = data_dir();
    let transport = TokioChildProcess::new(tokio::process::Command::new(idraft()).configure(|c| {
        c.arg("--mcp-stdio")
            .env("IDRAFT_DATA_DIR", dir.path())
            .env("IDRAFT_MCP_IDLE_EXIT", "3")
            .env_remove("IDRAFT_BIN")
            .env_remove("APPDIR")
            .env_remove("APPIMAGE");
    }))
    .unwrap();
    let client = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("stdio-agent", "1"),
    )
    .serve(transport)
    .await
    .expect("idraft --mcp-stdio answers on stdio");
    let tools = client.list_all_tools().await.unwrap();
    assert!(tools.iter().any(|t| t.name == "project_new"));
    assert!(listening(port), "headless IDraft was started");
    let _ = client.cancel().await;
    let deadline = Instant::now() + Duration::from_secs(15);
    while listening(port) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!listening(port), "headless IDraft exits once idle");
}

#[test]
fn mcp_stdio_inside_an_appimage_starts_the_image() {
    let (dir, _port) = data_dir();
    let image = dir.path().join("IDraft.AppImage");
    let out = Command::new(idraft())
        .arg("--mcp-stdio")
        .env("IDRAFT_DATA_DIR", dir.path())
        .env_remove("IDRAFT_BIN")
        .env("APPDIR", idraft().parent().unwrap())
        .env("APPIMAGE", &image)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    // The (missing) image is what it tried to start, not the mounted binary.
    assert!(err.contains(&*image.to_string_lossy()), "{err}");
}
