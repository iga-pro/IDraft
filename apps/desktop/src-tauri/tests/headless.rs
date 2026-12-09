//! Runs the real `idraft --headless` binary.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use idraft_mcp_server::McpConfig;
use rmcp::ServiceExt;
use rmcp::model::{ClientCapabilities, ClientConfig, Implementation};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn data_dir(enabled: bool, port: u16) -> (tempfile::TempDir, McpConfig) {
    let dir = tempfile::tempdir().unwrap();
    let cfg = McpConfig {
        enabled,
        port,
        token: McpConfig::new_token(),
    };
    cfg.save(dir.path()).unwrap();
    (dir, cfg)
}

fn spawn(dir: &tempfile::TempDir, extra: &[&str]) -> (Child, mpsc::Receiver<String>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_idraft"))
        .arg("--headless")
        .args(extra)
        .env("IDRAFT_DATA_DIR", dir.path())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    (child, rx)
}

fn wait_exit(child: &mut Child, within: Duration) -> Option<i32> {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    None
}

#[tokio::test(flavor = "multi_thread")]
async fn headless_serves_and_exits_when_idle() {
    let port = free_port();
    let (dir, cfg) = data_dir(true, port);
    let (mut child, lines) = spawn(&dir, &["--idle-exit", "3"]);
    let line = lines.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(
        line,
        format!("IDraft MCP listening on http://127.0.0.1:{port}/mcp")
    );

    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!("http://127.0.0.1:{port}/mcp"))
            .auth_header(cfg.token.clone()),
    );
    let client = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("headless-test", "1"),
    )
    .serve(transport)
    .await
    .unwrap();
    let tools = client.list_all_tools().await.unwrap();
    assert!(tools.iter().any(|t| t.name == "project_new"));
    let _ = client.cancel().await;

    let code = tokio::task::spawn_blocking(move || wait_exit(&mut child, Duration::from_secs(10)))
        .await
        .unwrap();
    assert_eq!(code, Some(0));
}

#[test]
fn headless_port_in_use_exits_3() {
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = busy.local_addr().unwrap().port();
    let (dir, _) = data_dir(true, port);
    let (mut child, lines) = spawn(&dir, &[]);
    assert_eq!(wait_exit(&mut child, Duration::from_secs(20)), Some(3));
    let out: Vec<String> = lines.try_iter().collect();
    assert!(
        out.iter()
            .any(|l| l.contains(&format!("port {port} is in use"))),
        "{out:?}"
    );
}

#[test]
fn headless_refuses_when_mcp_is_off_exits_4() {
    let (dir, _) = data_dir(false, free_port());
    let (mut child, lines) = spawn(&dir, &[]);
    assert_eq!(wait_exit(&mut child, Duration::from_secs(20)), Some(4));
    let out: Vec<String> = lines.try_iter().collect();
    assert!(out.iter().any(|l| l.contains("turned off")), "{out:?}");
}
