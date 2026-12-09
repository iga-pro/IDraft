//! The MCP server inside the window: started from `mcp.json`, restarted when
//! the person changes the port, turns it off, or makes a new token.

use std::path::PathBuf;
use std::time::SystemTime;

use idraft_mcp_server::{
    ActivityEntry, ClientPresence, McpConfig, ServeError, ServerHandle, SharedEngine, serve,
};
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
        match serve(self.engine.clone(), &self.cfg).await {
            Ok(handle) => self.handle = Some(handle),
            Err(ServeError::PortInUse(_)) => self.serve_error = Some("port_in_use".into()),
            Err(ServeError::Io(_)) => self.serve_error = Some("io".into()),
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
