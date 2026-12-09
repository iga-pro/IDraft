//! Built-in commands.

mod agent;
mod history;
mod library;
mod project;

use crate::registry::Registry;

pub(crate) fn register_builtins(r: &mut Registry) {
    project::register(r);
    history::register(r);
    agent::register(r);
    library::register(r);
}

/// Parameters of commands that take none.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoParams {}

/// Result of commands that return nothing.
#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct Empty {}
