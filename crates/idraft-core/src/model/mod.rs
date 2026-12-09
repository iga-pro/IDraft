//! Project document model and change recording.

mod change;
mod document;

pub use change::{Change, Direction, Recorder, Target};
pub use document::{Document, Entity, EntityId, FORMAT_VERSION, ProjectMeta};
