//! Built-in commands.

mod agent;
mod erc;
mod export;
mod history;
mod import;
mod library;
mod project;
mod sch;
mod sch_annotate;
mod sch_connect;
mod sch_edit;
mod sch_query;
mod sch_wire;
pub(crate) mod view;

use crate::registry::Registry;

pub(crate) fn register_builtins(r: &mut Registry) {
    project::register(r);
    history::register(r);
    agent::register(r);
    library::register(r);
    sch::register(r);
    sch_edit::register(r);
    sch_query::register(r);
    sch_connect::register(r);
    sch_annotate::register(r);
    erc::register(r);
    view::register(r);
    export::register(r);
    sch_wire::register(r);
    import::register(r);
}

/// Parameters of commands that take none.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoParams {}

/// Result of commands that return nothing.
#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct Empty {}
