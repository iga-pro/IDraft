//! The MCP server inside the window: started from `mcp.json`, restarted when
//! the person changes the port, turns it off, or makes a new token.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use idraft_mcp_server::{
    ActivityEntry, ClientPresence, McpConfig, ServeError, ServerHandle, SharedEngine,
    request_handover, serve,
};

/// How long to wait for a background IDraft to free the port after handing
/// over: up to 50 × 100 ms.
const TAKE_PORT_TRIES: u32 = 50;
const TAKE_PORT_WAIT: Duration = Duration::from_millis(100);
use serde::Serialize;

/// What the "AI agents" settings and the status bar show.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct McpStatus {
    pub enabled: bool,
    pub port: u16,
    pub running: bool,
    /// `port_in_use` or `io`.
    pub error: Option<String>,
    pub token: String,
    pub clients: Vec<ClientPresence>,
    pub recent: Vec<ActivityEntry>,
}

pub struct McpRuntime {
    engine: SharedEngine,
    dir: PathBuf,
    cfg: McpConfig,
    handle: Option<ServerHandle>,
    /// Why the server is not running: `port_in_use` or `io`.
    serve_error: Option<String>,
    /// `mcp.json` could not be read or saved.
    config_error: bool,
}

impl McpRuntime {
    /// Reads `dir/mcp.json` (creating it if missing). If it cannot be read
    /// the server stays off and the status reports `io`.
    pub fn load(engine: SharedEngine, dir: PathBuf) -> Self {
        let (cfg, config_error) = match McpConfig::load_or_create(&dir) {
            Ok(cfg) => (cfg, false),
            Err(_) => (
                McpConfig {
                    enabled: false,
                    port: idraft_mcp_server::DEFAULT_PORT,
                    token: McpConfig::new_token(),
                },
                true,
            ),
        };
        Self {
            engine,
            dir,
            cfg,
            handle: None,
            serve_error: None,
            config_error,
        }
    }

    /// Starts the server if it is enabled. Must run on a Tokio runtime.
    pub async fn start(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.shutdown().await;
        }
        self.serve_error = None;
        if !self.cfg.enabled {
            return;
        }
        let mut result = serve(self.engine.clone(), &self.cfg).await;
        if matches!(result, Err(ServeError::PortInUse(_))) && self.take_over_background().await {
            // The background IDraft releases the port as it exits.
            for _ in 0..TAKE_PORT_TRIES {
                tokio::time::sleep(TAKE_PORT_WAIT).await;
                result = serve(self.engine.clone(), &self.cfg).await;
                if !matches!(result, Err(ServeError::PortInUse(_))) {
                    break;
                }
            }
        }
        match result {
            Ok(handle) => self.handle = Some(handle),
            Err(ServeError::PortInUse(_)) => self.serve_error = Some("port_in_use".into()),
            Err(ServeError::Io(_)) => self.serve_error = Some("io".into()),
        }
    }

    /// When an agent started IDraft in the background (`--headless`) before
    /// the person opened the window, that IDraft holds the port and the
    /// agent's work. If the window has no project yet, take both over, so the
    /// person sees what the agent did and the agent keeps working here.
    async fn take_over_background(&self) -> bool {
        if self.engine.state().project.is_some() {
            return false;
        }
        match request_handover(self.cfg.port, &self.cfg.token).await {
            Ok(session) => match self.engine.take_over(session) {
                Ok(()) => true,
                Err(e) => {
                    eprintln!("IDraft: could not take over the background project: {e}");
                    true
                }
            },
            // Another program, or nothing that hands over: keep "port in use".
            Err(_) => false,
        }
    }

    /// Saves the new settings and restarts the server with them.
    pub async fn set(&mut self, enabled: bool, port: u16) -> McpStatus {
        self.cfg.enabled = enabled;
        self.cfg.port = port;
        self.save_and_restart().await
    }

    /// Replaces the token; clients holding the old one are refused.
    pub async fn new_token(&mut self) -> McpStatus {
        self.cfg.token = McpConfig::new_token();
        self.save_and_restart().await
    }

    async fn save_and_restart(&mut self) -> McpStatus {
        self.config_error = self.cfg.save(&self.dir).is_err();
        self.start().await;
        self.status()
    }

    pub fn status(&self) -> McpStatus {
        let activity = self.engine.activity();
        McpStatus {
            enabled: self.cfg.enabled,
            port: self.cfg.port,
            running: self.handle.is_some(),
            error: self
                .serve_error
                .clone()
                .or_else(|| self.config_error.then(|| "io".to_string())),
            token: self.cfg.token.clone(),
            clients: activity.clients(SystemTime::now()),
            recent: activity.recent(),
        }
    }
}
