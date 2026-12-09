//! Runs the real `idraft-mcp` against the real `idraft --headless`.
//! Both binaries must be built: `cargo test --workspace` builds them.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use idraft_mcp_server::McpConfig;
use rmcp::ServiceExt;
use rmcp::model::{
    CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation,
    ReadResourceRequestParams, ResourceContents,
};
use rmcp::transport::{ConfigureCommandExt, TokioChildProcess};
use serde_json::json;

fn bridge() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_idraft-mcp"))
}

fn idraft() -> PathBuf {
    let exe = bridge().with_file_name(format!("idraft{}", std::env::consts::EXE_SUFFIX));
    assert!(
        exe.exists(),
        "{} is missing: run `cargo build -p idraft-desktop` (cargo test --workspace does it)",
        exe.display()
    );
    exe
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn data_dir(port: u16) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    McpConfig {
        enabled: true,
        port,
        token: McpConfig::new_token(),
    }
    .save(dir.path())
    .unwrap();
    dir
}

fn listening(port: u16) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
}

fn wait_until(within: Duration, mut f: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

struct KillOnDrop(Child);
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn connect(
    dir: &tempfile::TempDir,
    envs: &[(&str, &str)],
) -> rmcp::service::RunningService<rmcp::RoleClient, ClientConfig> {
    let transport = TokioChildProcess::new(tokio::process::Command::new(bridge()).configure(|c| {
        c.env("IDRAFT_DATA_DIR", dir.path());
        for (k, v) in envs {
            c.env(k, v);
        }
    }))
    .unwrap();
    ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("stdio-agent", "1"),
    )
    .serve(transport)
    .await
    .expect("bridge answers on stdio")
}

#[tokio::test(flavor = "multi_thread")]
async fn stdio_lists_and_calls_tools_with_running_headless() {
    let port = free_port();
    let dir = data_dir(port);
    let _headless = KillOnDrop(
        Command::new(idraft())
            .arg("--headless")
            .env("IDRAFT_DATA_DIR", dir.path())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    assert!(wait_until(Duration::from_secs(20), || listening(port)));

    let client = connect(&dir, &[]).await;
    let tools = client.list_all_tools().await.unwrap();
    assert!(tools.iter().any(|t| t.name == "project_set_name"));

    for (name, args) in [
        ("project_new", json!({"name": "Board"})),
        ("project_set_name", json!({"name": "Bridged"})),
    ] {
        let r = client
            .call_tool(
                CallToolRequestParams::new(name).with_arguments(args.as_object().unwrap().clone()),
            )
            .await
            .unwrap();
        assert_ne!(r.is_error, Some(true), "{name}: {r:?}");
    }
    let bad = client
        .call_tool(
            CallToolRequestParams::new("project_set_name").with_arguments(serde_json::Map::new()),
        )
        .await
        .unwrap();
    assert_eq!(bad.is_error, Some(true));

    let resources = client.list_all_resources().await.unwrap();
    assert!(resources.iter().any(|r| r.uri == "idraft://project/state"));
    let state = client
        .read_resource(ReadResourceRequestParams::new("idraft://project/state"))
        .await
        .unwrap();
    let ResourceContents::TextResourceContents { text, .. } = &state.contents[0] else {
        panic!("state is text");
    };
    assert!(text.contains("Bridged"), "{text}");
    // The step is attributed to the stdio client, not to the bridge.
    assert!(text.contains("stdio-agent"), "{text}");
    let _ = client.cancel().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn stdio_starts_headless_when_none_running() {
    let port = free_port();
    let dir = data_dir(port);
    assert!(!listening(port));
    let client = connect(
        &dir,
        &[
            ("IDRAFT_BIN", idraft().to_str().unwrap()),
            ("IDRAFT_MCP_IDLE_EXIT", "3"),
        ],
    )
    .await;
    let tools = client.list_all_tools().await.unwrap();
    assert!(tools.iter().any(|t| t.name == "project_new"));
    assert!(listening(port), "headless IDraft was started");
    let _ = client.cancel().await;
    assert!(
        wait_until(Duration::from_secs(15), || !listening(port)),
        "headless IDraft exits once idle"
    );
}

#[test]
fn stdio_reports_missing_idraft() {
    let dir = data_dir(free_port());
    let out = Command::new(bridge())
        .env("IDRAFT_DATA_DIR", dir.path())
        .env("IDRAFT_BIN", "")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("IDraft is not installed next to idraft-mcp"),
        "{err}"
    );
}

#[test]
fn stdio_reports_port_taken_by_another_program() {
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = busy.local_addr().unwrap().port();
    // Something listens, but it is not IDraft: requests get no MCP answer.
    std::thread::spawn(move || {
        for s in busy.incoming() {
            drop(s);
        }
    });
    let dir = data_dir(port);
    let out = Command::new(bridge())
        .env("IDRAFT_DATA_DIR", dir.path())
        .env("IDRAFT_BIN", idraft())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains(&format!("port {port} is used by another program")),
        "{err}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn stdio_restarts_headless_that_exited_while_idle() {
    let port = free_port();
    let dir = data_dir(port);
    let client = connect(
        &dir,
        &[
            ("IDRAFT_BIN", idraft().to_str().unwrap()),
            ("IDRAFT_MCP_IDLE_EXIT", "2"),
        ],
    )
    .await;
    client.list_all_tools().await.unwrap();
    assert!(
        wait_until(Duration::from_secs(15), || !listening(port)),
        "headless IDraft exits once idle"
    );
    let r = client
        .call_tool(
            CallToolRequestParams::new("project_new")
                .with_arguments(json!({"name": "Again"}).as_object().unwrap().clone()),
        )
        .await
        .expect("the bridge starts IDraft again");
    assert_ne!(r.is_error, Some(true), "{r:?}");
    let _ = client.cancel().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn stdio_follows_a_new_token_and_port() {
    let port = free_port();
    let dir = data_dir(port);
    let client = connect(
        &dir,
        &[
            ("IDRAFT_BIN", idraft().to_str().unwrap()),
            ("IDRAFT_MCP_IDLE_EXIT", "2"),
        ],
    )
    .await;
    client.list_all_tools().await.unwrap();
    assert!(
        wait_until(Duration::from_secs(15), || !listening(port)),
        "headless IDraft exits once idle"
    );
    // The person makes a new token and picks another port in Settings.
    let new_port = free_port();
    McpConfig {
        enabled: true,
        port: new_port,
        token: McpConfig::new_token(),
    }
    .save(dir.path())
    .unwrap();
    let r = client
        .call_tool(
            CallToolRequestParams::new("project_new")
                .with_arguments(json!({"name": "New token"}).as_object().unwrap().clone()),
        )
        .await
        .expect("the bridge reads the new settings");
    assert_ne!(r.is_error, Some(true), "{r:?}");
    assert!(listening(new_port), "IDraft was started on the new port");
    let _ = client.cancel().await;
}
