//! Serves MCP on stdio and forwards every request to IDraft over HTTP.

use std::path::PathBuf;
use std::time::Duration;

use idraft_mcp_server::{McpConfig, UNNAMED_AGENT, instructions};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, ClientCapabilities, ClientConfig, Implementation,
    ListResourcesResult, ListToolsResult, PaginatedRequestParams, ReadResourceRequestParams,
    ReadResourceResponse, ServerCapabilities, ServerConfig,
};
use rmcp::service::{RequestContext, RunningService, ServiceError};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::{ErrorData as McpError, RoleClient, RoleServer, ServerHandler, ServiceExt};
use tokio::sync::Mutex;

use crate::launch::{self, LaunchError};

type Upstream = RunningService<RoleClient, ClientConfig>;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Opens an MCP client to IDraft that introduces itself as `name`.
pub async fn connect(cfg: &McpConfig, name: &str) -> Result<Upstream, String> {
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!("http://127.0.0.1:{}/mcp", cfg.port))
            .auth_header(cfg.token.clone()),
    );
    let client = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new(name, env!("CARGO_PKG_VERSION")),
    );
    match tokio::time::timeout(CONNECT_TIMEOUT, client.serve(transport)).await {
        Ok(Ok(up))
            if up
                .peer_info()
                .and_then(|i| i.server_info.clone())
                .is_some_and(|s| s.name == "idraft") =>
        {
            Ok(up)
        }
        Ok(Ok(_)) => Err("the server there is not IDraft".into()),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("no answer".into()),
    }
}

/// Starts IDraft if needed and checks that IDraft answers on the port.
pub async fn check(cfg: &McpConfig) -> Result<(), String> {
    let launch_cfg = cfg.clone();
    tokio::task::spawn_blocking(move || launch::ensure_running(&launch_cfg))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e: LaunchError| e.to_string())?;
    let probe = connect(cfg, "idraft-mcp").await.map_err(|why| {
        format!(
            "port {} is used by another program, or IDraft there does not accept the saved token ({why})",
            cfg.port
        )
    })?;
    let _ = probe.cancel().await;
    Ok(())
}

pub struct Bridge {
    /// The app data folder holding `mcp.json`.
    dir: PathBuf,
    /// The settings last read from `mcp.json`.
    cfg: std::sync::Mutex<McpConfig>,
    upstream: Mutex<Option<Upstream>>,
}

impl Bridge {
    pub fn new(dir: PathBuf, cfg: McpConfig) -> Self {
        Self {
            dir,
            cfg: std::sync::Mutex::new(cfg),
            upstream: Mutex::new(None),
        }
    }

    /// Re-reads `mcp.json`: the person may have made a new token or picked
    /// another port while this bridge was running. Keeps the last settings
    /// if the file cannot be read.
    fn current_cfg(&self) -> McpConfig {
        let mut cfg = self.cfg.lock().expect("settings lock");
        if let Ok(fresh) = McpConfig::load_or_create(&self.dir) {
            *cfg = fresh;
        }
        cfg.clone()
    }

    /// Runs `f` on the upstream client, connecting as the stdio client's
    /// name. If IDraft went away (it exits when idle), starts it again and
    /// retries once.
    async fn forward<T, F, Fut>(
        &self,
        context: &RequestContext<RoleServer>,
        f: F,
    ) -> Result<T, McpError>
    where
        F: Fn(rmcp::Peer<RoleClient>) -> Fut,
        Fut: Future<Output = Result<T, ServiceError>>,
    {
        let name = context
            .client_info()
            .map(|i| i.name.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| UNNAMED_AGENT.to_string());
        let mut retried = false;
        loop {
            let peer = {
                let mut slot = self.upstream.lock().await;
                if slot.is_none() {
                    let cfg = self.current_cfg();
                    if retried {
                        check(&cfg).await.map_err(unreachable)?;
                    }
                    *slot = Some(connect(&cfg, &name).await.map_err(unreachable)?);
                }
                slot.as_ref().expect("connected above").peer().clone()
            };
            match f(peer).await {
                Ok(v) => return Ok(v),
                Err(ServiceError::McpError(e)) => return Err(e),
                Err(e) if !retried => {
                    eprintln!("idraft-mcp: lost IDraft ({e}); reconnecting");
                    *self.upstream.lock().await = None;
                    retried = true;
                }
                Err(e) => return Err(unreachable(e.to_string())),
            }
        }
    }
}

fn unreachable(why: String) -> McpError {
    McpError::internal_error(format!("IDraft is not reachable: {why}"), None)
}

impl ServerHandler for Bridge {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_server_info(Implementation::new("idraft", env!("CARGO_PKG_VERSION")))
        .with_instructions(instructions())
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        self.forward(&context, |p| {
            let r = request.clone();
            async move { p.list_tools(r).await }
        })
        .await
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        self.forward(&context, |p| {
            let r = request.clone();
            async move { p.call_tool_once(r).await }
        })
        .await
    }

    async fn list_resources(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        self.forward(&context, |p| {
            let r = request.clone();
            async move { p.list_resources(r).await }
        })
        .await
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        self.forward(&context, |p| {
            let r = request.clone();
            async move { p.read_resource_once(r).await }
        })
        .await
    }
}

/// Checks IDraft, then serves stdio until the agent closes it.
pub async fn run(dir: PathBuf, cfg: McpConfig) -> Result<(), String> {
    check(&cfg).await?;
    let service = Bridge::new(dir, cfg)
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|e| e.to_string())?;
    service.waiting().await.map_err(|e| e.to_string())?;
    Ok(())
}
