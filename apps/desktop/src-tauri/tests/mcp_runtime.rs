use idraft_core::engine::Engine;
use idraft_desktop::mcp::McpRuntime;
use idraft_mcp_server::{McpConfig, SharedEngine};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn runtime(enabled: bool, port: u16) -> (tempfile::TempDir, McpRuntime) {
    let (dir, rt, _) = runtime_with_engine(enabled, port);
    (dir, rt)
}

fn runtime_with_engine(enabled: bool, port: u16) -> (tempfile::TempDir, McpRuntime, SharedEngine) {
    let engine = SharedEngine::new(Engine::new());
    let dir = tempfile::tempdir().unwrap();
    McpConfig {
        enabled,
        port,
        token: McpConfig::new_token(),
    }
    .save(dir.path())
    .unwrap();
    let rt = McpRuntime::load(engine.clone(), dir.path().to_path_buf());
    (dir, rt, engine)
}

/// HTTP status of a ping to `/mcp` with `token`, or `None` if nothing listens.
async fn status_with(port: u16, token: &str) -> Option<u16> {
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .ok()?;
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nAuthorization: Bearer {token}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).await.ok()?;
    let mut buf = vec![0; 64];
    let n = s.read(&mut buf).await.ok()?;
    String::from_utf8_lossy(&buf[..n])
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

#[tokio::test]
async fn starts_when_enabled_and_reports_status() {
    let port = free_port();
    let (_dir, mut rt) = runtime(true, port);
    rt.start().await;
    let st = rt.status();
    assert!(st.enabled && st.running);
    assert_eq!(st.port, port);
    assert_eq!(st.error, None);
    assert_ne!(status_with(port, &st.token).await, Some(401));
    assert!(status_with(port, &st.token).await.is_some());
}

#[tokio::test]
async fn stays_off_when_disabled() {
    let port = free_port();
    let (_dir, mut rt) = runtime(false, port);
    rt.start().await;
    assert!(!rt.status().running);
    assert_eq!(status_with(port, "x").await, None);
}

#[tokio::test]
async fn set_saves_and_restarts() {
    let (port, other) = (free_port(), free_port());
    let (dir, mut rt) = runtime(true, port);
    rt.start().await;
    let st = rt.set(true, other).await;
    assert!(st.running);
    assert_eq!(st.port, other);
    assert_eq!(status_with(port, &st.token).await, None);
    assert!(status_with(other, &st.token).await.is_some());
    let st = rt.set(false, other).await;
    assert!(!st.running);
    assert_eq!(status_with(other, &st.token).await, None);
    let saved = McpConfig::load_or_create(dir.path()).unwrap();
    assert!(!saved.enabled);
    assert_eq!(saved.port, other);
}

#[tokio::test]
async fn new_token_locks_out_the_old_one() {
    let port = free_port();
    let (dir, mut rt) = runtime(true, port);
    rt.start().await;
    let old = rt.status().token;
    let st = rt.new_token().await;
    assert_ne!(st.token, old);
    assert_eq!(status_with(port, &old).await, Some(401));
    assert_ne!(status_with(port, &st.token).await, Some(401));
    assert_eq!(
        McpConfig::load_or_create(dir.path()).unwrap().token,
        st.token
    );
}

#[tokio::test]
async fn busy_port_is_reported_not_fatal() {
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = busy.local_addr().unwrap().port();
    let (_dir, mut rt) = runtime(true, port);
    rt.start().await;
    let st = rt.status();
    assert!(st.enabled && !st.running);
    assert_eq!(st.error.as_deref(), Some("port_in_use"));
}

#[tokio::test]
async fn unreadable_settings_keep_the_server_off_and_say_so() {
    let file = tempfile::NamedTempFile::new().unwrap();
    // A file where the data folder should be: nothing can be read or saved.
    let mut rt = McpRuntime::load(SharedEngine::new(Engine::new()), file.path().join("data"));
    rt.start().await;
    let st = rt.status();
    assert!(!st.enabled && !st.running);
    assert_eq!(st.error.as_deref(), Some("io"));
    let st = rt.set(true, free_port()).await;
    assert_eq!(
        st.error.as_deref(),
        Some("io"),
        "save failed, still reported"
    );
}

/// Starts `idraft --headless` on the runtime's data dir, lets an agent make
/// a project there, and returns the running process.
async fn headless_with_agent_work(dir: &std::path::Path, port: u16) -> std::process::Child {
    use rmcp::ServiceExt;
    use rmcp::model::{CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation};
    use rmcp::transport::StreamableHttpClientTransport;
    use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;

    let child = std::process::Command::new(env!("CARGO_BIN_EXE_idraft"))
        .arg("--headless")
        .env("IDRAFT_DATA_DIR", dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..200 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let token = McpConfig::load_or_create(dir).unwrap().token;
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!("http://127.0.0.1:{port}/mcp"))
            .auth_header(token),
    );
    let client = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("claude-desktop", "1"),
    )
    .serve(transport)
    .await
    .unwrap();
    for (tool, name) in [
        ("project_new", "Board"),
        ("project_set_name", "Agent board"),
    ] {
        let args = serde_json::json!({ "name": name });
        let r = client
            .call_tool(
                CallToolRequestParams::new(tool).with_arguments(args.as_object().unwrap().clone()),
            )
            .await
            .unwrap();
        assert_ne!(r.is_error, Some(true), "{r:?}");
    }
    let _ = client.cancel().await;
    child
}

#[tokio::test(flavor = "multi_thread")]
async fn window_takes_over_from_background_idraft() {
    let port = free_port();
    let (dir, mut rt, engine) = runtime_with_engine(true, port);
    let mut headless = headless_with_agent_work(dir.path(), port).await;

    rt.start().await;
    let st = rt.status();
    assert!(st.running, "the window serves the port: {:?}", st.error);
    let state = engine.state();
    assert_eq!(state.project.unwrap().name, "Agent board");
    assert_eq!(state.undo_label.as_deref(), Some("project_set_name"));
    assert_eq!(
        state.undo_origin,
        Some(idraft_core::history::Origin::Agent {
            session: "claude-desktop".into()
        })
    );
    let exit = tokio::task::spawn_blocking(move || headless.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(exit.success(), "background IDraft exits cleanly: {exit}");
}

#[tokio::test(flavor = "multi_thread")]
async fn window_with_a_project_leaves_background_idraft_alone() {
    let port = free_port();
    let (dir, mut rt, engine) = runtime_with_engine(true, port);
    engine
        .execute(
            "project_new",
            serde_json::json!({"name": "Mine"}),
            idraft_core::history::Origin::Human,
        )
        .unwrap();
    let mut headless = headless_with_agent_work(dir.path(), port).await;

    rt.start().await;
    let st = rt.status();
    assert_eq!(st.error.as_deref(), Some("port_in_use"));
    assert_eq!(engine.state().project.unwrap().name, "Mine");
    assert!(headless.try_wait().unwrap().is_none(), "still running");
    let _ = headless.kill();
    let _ = headless.wait();
}

const LIBRARY_FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../crates/idraft-library/tests/fixtures/search"
);

#[tokio::test]
async fn agent_searches_library_over_mcp() {
    use rmcp::ServiceExt;
    use rmcp::model::{CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation};
    use rmcp::transport::StreamableHttpClientTransport;
    use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
    use serde_json::{Value, json};

    let data = tempfile::tempdir().unwrap();
    let engine = SharedEngine::new(idraft_desktop::libraries::engine_with_library(data.path()));
    let port = free_port();
    McpConfig {
        enabled: true,
        port,
        token: McpConfig::new_token(),
    }
    .save(data.path())
    .unwrap();
    let mut rt = McpRuntime::load(engine.clone(), data.path().to_path_buf());
    rt.start().await;
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!("http://127.0.0.1:{port}/mcp"))
            .auth_header(rt.status().token),
    );
    let client = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("library-agent", "1"),
    )
    .serve(transport)
    .await
    .expect("client connects");

    let tools = client.list_all_tools().await.unwrap();
    let library_tools = tools
        .iter()
        .filter(|t| t.name.starts_with("library_"))
        .count();
    assert_eq!(library_tools, 10);

    let call = async |name: &str, args: Value| {
        client
            .call_tool(
                CallToolRequestParams::new(name.to_string())
                    .with_arguments(args.as_object().cloned().unwrap_or_default()),
            )
            .await
            .unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    // No libraries yet: the error says what to do.
    let r = call("library_search", json!({"query": "резистор"})).await;
    assert_eq!(r.is_error, Some(true));
    let err = r.structured_content.unwrap();
    assert_eq!(err["code"], "no_libraries", "{err}");

    let folder = std::path::Path::new(LIBRARY_FIXTURES)
        .canonicalize()
        .unwrap();
    let r = call("library_add_folder", json!({"path": folder})).await;
    assert_eq!(r.is_error, Some(false), "{:?}", r.content);
    let job = r.structured_content.unwrap()["result"]["job_id"].clone();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let r = call("library_job", json!({"job_id": job})).await;
        let state = r.structured_content.unwrap()["result"]["state"].clone();
        if state == "done" {
            break;
        }
        assert_ne!(state, "failed");
        assert!(
            std::time::Instant::now() < deadline,
            "indexing did not finish"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    let r = call("library_search", json!({"query": "резистор 10к 0603"})).await;
    assert_eq!(r.is_error, Some(false), "{:?}", r.content);
    let hit = r.structured_content.unwrap()["result"]["hits"][0].clone();
    assert_eq!(hit["kind"], "part", "{hit}");
    assert_eq!(hit["symbol_id"], "Device:R");
    assert_eq!(hit["footprint_id"], "Resistor_SMD:R_0603_1608Metric");
    assert_eq!(hit["value"], "10k");

    let r = call("library_get_symbol", json!({"id": "Device:R"})).await;
    assert_eq!(r.is_error, Some(false), "{:?}", r.content);
    let items = r.structured_content.unwrap()["result"]["views"][0]["view"]["items"].clone();
    assert!(items.as_array().is_some_and(|a| !a.is_empty()), "{items}");

    // Library calls need no open project and leave no undo step.
    assert!(engine.state().project.is_none());
    client.cancel().await.unwrap();
}
