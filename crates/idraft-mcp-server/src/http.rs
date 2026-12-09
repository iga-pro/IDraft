//! Streamable HTTP on 127.0.0.1 behind a bearer token.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio_util::sync::CancellationToken;

use crate::config::McpConfig;
use crate::server::IdraftServer;
use crate::shared::SharedEngine;

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("port {0} is in use by another program")]
    PortInUse(u16),
    #[error("cannot start the MCP server: {0}")]
    Io(String),
}

/// A running server; dropping it leaves the server running until
/// [`ServerHandle::shutdown`] is called or the runtime stops.
pub struct ServerHandle {
    /// The port actually bound (useful when the config asked for port 0).
    pub port: u16,
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<()>,
    activity: Arc<LastRequest>,
    handed_over: Arc<AtomicBool>,
}

/// Milliseconds since `start` of the most recent HTTP request.
struct LastRequest {
    start: Instant,
    ms: AtomicU64,
}

impl LastRequest {
    fn touch(&self) {
        let ms = self.start.elapsed().as_millis() as u64;
        self.ms.store(ms, Ordering::Relaxed);
    }
}

impl ServerHandle {
    /// Time since the last HTTP request of any kind (or since start).
    pub fn idle_for(&self) -> Duration {
        let last = Duration::from_millis(self.activity.ms.load(Ordering::Relaxed));
        self.activity.start.elapsed().saturating_sub(last)
    }

    /// True once the IDraft window took this process's project over
    /// ([`serve_handing_over`]); the server is then shutting down.
    pub fn handed_over(&self) -> bool {
        self.handed_over.load(Ordering::SeqCst)
    }

    pub async fn shutdown(self) {
        self.cancel.cancel();
        let _ = self.task.await;
    }
}

/// Compares in time independent of where the strings differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[derive(Clone)]
struct Guard {
    token: Arc<str>,
    activity: Arc<LastRequest>,
}

async fn require_token(State(guard): State<Guard>, req: Request, next: Next) -> Response {
    guard.activity.touch();
    let token = &guard.token;
    let ok = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|given| same(given.as_bytes(), token.as_bytes()));
    if ok {
        return next.run(req).await;
    }
    (
        StatusCode::UNAUTHORIZED,
        [
            (header::WWW_AUTHENTICATE, "Bearer realm=\"IDraft\""),
            (header::CONTENT_TYPE, "application/json"),
        ],
        r#"{"error":"missing or wrong token; copy the connection settings from IDraft (Connect AI)"}"#,
    )
        .into_response()
}

/// Where a background IDraft hands its project to the window.
pub const HANDOVER_PATH: &str = "/idraft/handover";

/// Binds `127.0.0.1:<cfg.port>` and serves MCP at `/mcp`.
pub async fn serve(engine: SharedEngine, cfg: &McpConfig) -> Result<ServerHandle, ServeError> {
    serve_inner(engine, cfg, false).await
}

/// [`serve`] for a background IDraft (`--headless`): also answers
/// `POST /idraft/handover` (same token) with the open project and its undo
/// history, then stops serving, so the window that asked can take the port.
pub async fn serve_handing_over(
    engine: SharedEngine,
    cfg: &McpConfig,
) -> Result<ServerHandle, ServeError> {
    serve_inner(engine, cfg, true).await
}

async fn serve_inner(
    engine: SharedEngine,
    cfg: &McpConfig,
    handover: bool,
) -> Result<ServerHandle, ServeError> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, cfg.port));
    let listener = tokio::net::TcpListener::bind(addr).await.map_err(|e| {
        if e.kind() == io::ErrorKind::AddrInUse {
            ServeError::PortInUse(cfg.port)
        } else {
            ServeError::Io(e.to_string())
        }
    })?;
    let port = listener
        .local_addr()
        .map_err(|e| ServeError::Io(e.to_string()))?
        .port();

    let activity = Arc::new(LastRequest {
        start: Instant::now(),
        ms: AtomicU64::new(0),
    });
    let guard = Guard {
        token: cfg.token.as_str().into(),
        activity: activity.clone(),
    };
    let cancel = CancellationToken::new();
    let handover_engine = engine.clone();
    let config = StreamableHttpServerConfig::default()
        .with_allowed_origins([
            format!("http://127.0.0.1:{port}"),
            format!("http://localhost:{port}"),
        ])
        .with_cancellation_token(cancel.child_token());
    let service: StreamableHttpService<IdraftServer, LocalSessionManager> =
        StreamableHttpService::new(
            move || Ok(IdraftServer::new(engine.clone())),
            Default::default(),
            config,
        );
    let handed_over = Arc::new(AtomicBool::new(false));
    let mut router = Router::new().route_service("/mcp", service);
    if handover {
        let (engine, cancel, flag) = (handover_engine, cancel.clone(), handed_over.clone());
        router = router.route(
            HANDOVER_PATH,
            post(move || async move {
                let body = serde_json::json!({ "session": engine.hand_over() }).to_string();
                flag.store(true, Ordering::SeqCst);
                // Graceful shutdown still delivers this answer.
                cancel.cancel();
                ([(header::CONTENT_TYPE, "application/json")], body)
            }),
        );
    }
    let router = router.layer(middleware::from_fn_with_state(guard, require_token));

    let stop = cancel.clone();
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move { stop.cancelled_owned().await })
            .await;
    });
    Ok(ServerHandle {
        port,
        cancel,
        task,
        activity,
        handed_over,
    })
}

/// Asks the IDraft serving `port` to hand over its project
/// ([`serve_handing_over`]). Returns the session for
/// `SharedEngine::take_over`, or why not (not IDraft, wrong token, a window
/// rather than a background IDraft, no answer).
pub async fn request_handover(port: u16, token: &str) -> Result<serde_json::Value, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let exchange = async {
        let mut s = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(|e| e.to_string())?;
        let req = format!(
            "POST {HANDOVER_PATH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Authorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        s.write_all(req.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).await.map_err(|e| e.to_string())?;
        Ok::<_, String>(raw)
    };
    let raw = tokio::time::timeout(Duration::from_secs(10), exchange)
        .await
        .map_err(|_| "no answer".to_string())??;
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n").ok_or("not HTTP")?;
    let status = head.split_whitespace().nth(1).unwrap_or("");
    if status != "200" {
        return Err(format!("answered {status}"));
    }
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    v.get("session")
        .cloned()
        .ok_or_else(|| "no session in the answer".into())
}
