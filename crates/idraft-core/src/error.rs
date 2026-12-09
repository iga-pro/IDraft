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
    Busy,
    TransactionAborted,
    UnsavedChanges,
    NoLibraries,
    Network,
    LibraryUnavailable,
}

impl ErrorCode {
    /// Every code, for translation checks and documentation.
    pub const ALL: [ErrorCode; 18] = [
        ErrorCode::UnknownCommand,
        ErrorCode::InvalidParams,
        ErrorCode::NoProject,
        ErrorCode::NothingToUndo,
        ErrorCode::NothingToRedo,
        ErrorCode::TransactionOpen,
        ErrorCode::NoTransaction,
        ErrorCode::NoPath,
        ErrorCode::Io,
        ErrorCode::InvalidFile,
        ErrorCode::FormatTooNew,
        ErrorCode::NotFound,
        ErrorCode::Busy,
        ErrorCode::TransactionAborted,
        ErrorCode::UnsavedChanges,
        ErrorCode::NoLibraries,
        ErrorCode::Network,
        ErrorCode::LibraryUnavailable,
    ];

    /// The wire name, identical to the serde representation.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::UnknownCommand => "unknown_command",
            ErrorCode::InvalidParams => "invalid_params",
            ErrorCode::NoProject => "no_project",
            ErrorCode::NothingToUndo => "nothing_to_undo",
            ErrorCode::NothingToRedo => "nothing_to_redo",
            ErrorCode::TransactionOpen => "transaction_open",
            ErrorCode::NoTransaction => "no_transaction",
            ErrorCode::NoPath => "no_path",
            ErrorCode::Io => "io",
            ErrorCode::InvalidFile => "invalid_file",
            ErrorCode::FormatTooNew => "format_too_new",
            ErrorCode::NotFound => "not_found",
            ErrorCode::Busy => "busy",
            ErrorCode::TransactionAborted => "transaction_aborted",
            ErrorCode::UnsavedChanges => "unsaved_changes",
            ErrorCode::NoLibraries => "no_libraries",
            ErrorCode::Network => "network",
            ErrorCode::LibraryUnavailable => "library_unavailable",
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lists_every_code_once() {
        // Adding a variant without listing it in ALL breaks this match.
        for c in ErrorCode::ALL {
            match c {
                ErrorCode::UnknownCommand
                | ErrorCode::InvalidParams
                | ErrorCode::NoProject
                | ErrorCode::NothingToUndo
                | ErrorCode::NothingToRedo
                | ErrorCode::TransactionOpen
                | ErrorCode::NoTransaction
                | ErrorCode::NoPath
                | ErrorCode::Io
                | ErrorCode::InvalidFile
                | ErrorCode::FormatTooNew
                | ErrorCode::NotFound
                | ErrorCode::Busy
                | ErrorCode::TransactionAborted
                | ErrorCode::UnsavedChanges
                | ErrorCode::NoLibraries
                | ErrorCode::Network
                | ErrorCode::LibraryUnavailable => {}
            }
        }
        let mut names: Vec<_> = ErrorCode::ALL.iter().map(|c| c.as_str()).collect();
        assert_eq!(names.len(), 18);
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 18);
        for c in ErrorCode::ALL {
            assert_eq!(serde_json::to_value(c).unwrap(), c.as_str());
        }
    }
}
