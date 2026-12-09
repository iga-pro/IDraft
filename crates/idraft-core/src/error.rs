//! Error type shared by every command.

use serde::Serialize;

/// Stable, machine-readable error codes. The UI maps them to translated
/// messages (`errors.<code>`), MCP clients receive them verbatim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    UnknownCommand,
    InvalidParams,
    NoProject,
    NothingToUndo,
    NothingToRedo,
    TransactionOpen,
    NoTransaction,
    NoPath,
    Io,
    InvalidFile,
    FormatTooNew,
    NotFound,
}

/// Error returned by core operations: a code plus a human-readable English message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{code:?}: {message}")]
pub struct CoreError {
    pub code: ErrorCode,
    pub message: String,
}

impl CoreError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}
