//! Streamable HTTP on 127.0.0.1 behind a bearer token.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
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

/// Binds `127.0.0.1:<cfg.port>` and serves MCP at `/mcp`.
pub async fn serve(engine: SharedEngine, cfg: &McpConfig) -> Result<ServerHandle, ServeError> {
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
    let router = Router::new()
        .route_service("/mcp", service)
        .layer(middleware::from_fn_with_state(guard, require_token));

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
    })
}
