use std::time::Duration;

use idraft_core::engine::Engine;
use idraft_mcp_server::{McpConfig, ServeError, ServerHandle, SharedEngine, serve};
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn start() -> (ServerHandle, McpConfig, SharedEngine) {
    let engine = SharedEngine::new(Engine::new());
    let cfg = McpConfig {
        enabled: true,
        port: 0,
        token: McpConfig::new_token(),
    };
    let handle = serve(engine.clone(), &cfg).await.expect("server starts");
    (handle, cfg, engine)
}

/// Sends one raw HTTP request and returns the status code.
async fn raw_status(port: u16, headers: &[(&str, &str)]) -> u16 {
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let mut req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = vec![0; 64];
    let n = s.read(&mut buf).await.unwrap();
    let head = String::from_utf8_lossy(&buf[..n]);
    head.split_whitespace().nth(1).unwrap().parse().unwrap()
}

#[tokio::test]
async fn lists_and_calls_tools_over_http() {
    let (handle, cfg, engine) = start().await;
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!(
            "http://127.0.0.1:{}/mcp",
            handle.port
        ))
        .auth_header(cfg.token.clone()),
    );
    let client = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("http-agent", "1"),
    )
    .serve(transport)
    .await
    .expect("client connects");
    let tools = client.list_all_tools().await.unwrap();
    assert_eq!(tools.len(), engine.commands().len());
    let r = client
        .call_tool(
            CallToolRequestParams::new("project_new")
                .with_arguments(json!({"name": "Over HTTP"}).as_object().unwrap().clone()),
        )
        .await
        .unwrap();
    assert_eq!(r.is_error, Some(false));
    assert_eq!(engine.state().project.unwrap().name, "Over HTTP");
    client.cancel().await.unwrap();
    handle.shutdown().await;
}

#[tokio::test]
async fn no_token_is_401() {
    let (handle, _, _) = start().await;
    assert_eq!(raw_status(handle.port, &[]).await, 401);
    handle.shutdown().await;
}

#[tokio::test]
async fn wrong_token_is_401() {
    let (handle, _, _) = start().await;
    let status = raw_status(handle.port, &[("Authorization", "Bearer nope")]).await;
    assert_eq!(status, 401);
    handle.shutdown().await;
}

#[tokio::test]
async fn right_token_is_accepted() {
    let (handle, cfg, _) = start().await;
    let auth = format!("Bearer {}", cfg.token);
    let status = raw_status(handle.port, &[("Authorization", &auth)]).await;
    assert_ne!(status, 401);
    assert_ne!(status, 403);
    handle.shutdown().await;
}

#[tokio::test]
async fn foreign_origin_is_403() {
    let (handle, cfg, _) = start().await;
    let auth = format!("Bearer {}", cfg.token);
    let status = raw_status(
        handle.port,
        &[("Authorization", &auth), ("Origin", "http://evil.example")],
    )
    .await;
    assert_eq!(status, 403);
    handle.shutdown().await;
}

#[tokio::test]
async fn port_in_use_is_reported() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let cfg = McpConfig {
        enabled: true,
        port,
        token: McpConfig::new_token(),
    };
    match serve(SharedEngine::new(Engine::new()), &cfg).await {
        Err(ServeError::PortInUse(p)) => assert_eq!(p, port),
        Err(e) => panic!("wrong error: {e}"),
        Ok(_) => panic!("bound a taken port"),
    }
}

#[tokio::test]
async fn shutdown_frees_port() {
    let (handle, _, _) = start().await;
    let port = handle.port;
    handle.shutdown().await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    std::net::TcpListener::bind(("127.0.0.1", port)).expect("port is free again");
}

#[tokio::test]
async fn idle_time_resets_on_any_request() {
    let (handle, cfg, _) = start().await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(handle.idle_for() >= Duration::from_millis(250));
    // Even a rejected request proves a client is around.
    raw_status(handle.port, &[]).await;
    assert!(handle.idle_for() < Duration::from_millis(200));
    let auth = format!("Bearer {}", cfg.token);
    raw_status(handle.port, &[("Authorization", &auth)]).await;
    assert!(handle.idle_for() < Duration::from_millis(200));
    handle.shutdown().await;
}
