//! IDraft's MCP server: every registry command becomes an MCP tool.
//!
//! [`SharedEngine`] is the one engine of a process, used by the window, the
//! MCP server and `--headless` alike.

mod activity;
mod shared;

pub use activity::{Activity, ActivityEntry, ClientPresence};
pub use shared::{EngineEvent, SharedEngine};
