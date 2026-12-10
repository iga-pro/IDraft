//! IDraft core: document model, command registry and undo/redo history.
//!
//! This crate must never depend on Tauri or any UI toolkit: it is shared by
//! the desktop app, the headless mode and the MCP server.

mod commands;
pub mod engine;
pub mod error;
pub mod history;
pub mod io;
pub mod library;
pub mod model;
pub mod registry;
pub mod schematic;

pub use error::{CoreError, ErrorCode};
pub use model::{
    Change, Direction, Document, Entity, EntityId, FORMAT_VERSION, ProjectMeta, Recorder, Target,
};
