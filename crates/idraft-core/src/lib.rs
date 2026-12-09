//! IDraft core: document model, command registry and undo/redo history.
//!
//! This crate must never depend on Tauri or any UI toolkit: it is shared by
//! the desktop app, the headless mode and the MCP server.

pub mod error;
pub mod history;
pub mod model;

pub use error::{CoreError, ErrorCode};
pub use model::{
    Change, Direction, Document, Entity, EntityId, FORMAT_VERSION, ProjectMeta, Recorder, Target,
};
