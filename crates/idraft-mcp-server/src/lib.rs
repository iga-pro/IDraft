//! IDraft's MCP server: every registry command becomes an MCP tool.
//!
//! [`SharedEngine`] is the one engine of a process, used by the window, the
//! MCP server and `--headless` alike.

mod activity;
mod server;
mod shared;
pub mod tools;

pub use activity::{Activity, ActivityEntry, ClientPresence};
pub use server::{GUIDE_URI, IdraftServer, STATE_URI, UNNAMED_AGENT};
pub use shared::{EngineEvent, SharedEngine};
