//! IDraft's MCP server: every registry command becomes an MCP tool.
//!
//! [`SharedEngine`] is the one engine of a process, used by the window, the
//! MCP server and `--headless` alike.

mod activity;
mod config;
mod http;
mod server;
mod shared;
pub mod tools;

pub use activity::{Activity, ActivityEntry, ClientPresence};
pub use config::{
    APP_IDENTIFIER, CONFIG_FILE, DEFAULT_PORT, McpConfig, app_data_dir, appimage_of,
    current_appimage,
};
pub use http::{
    HANDOVER_PATH, ServeError, ServerHandle, request_handover, serve, serve_handing_over,
};
pub use server::{GUIDE_URI, IdraftServer, STATE_URI, UNNAMED_AGENT, instructions};
pub use shared::{EngineEvent, SharedEngine};
