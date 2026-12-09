//! Command registry: every action in IDraft is a command registered here.
//! UI, MCP, plugins and hotkeys all go through it.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::engine::Ctx;
use crate::error::{CoreError, ErrorCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandKind {
    /// Changes the document; recorded for undo. Requires an open project.
    Mutating,
    /// Reads the document. Requires an open project.
    Query,
    /// Moves through history (undo, redo, transactions).
    History,
    /// Opens, creates or saves project files.
    File,
    /// Changes component libraries (downloads, folders). Needs no project,
    /// never waits for someone else's step, is not recorded for undo.
    Library,
    /// Reads component libraries; like `Library`, but changes nothing.
    LibraryQuery,
}

/// Public description of a command (also the source of MCP tool definitions).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CommandInfo {
    pub id: &'static str,
    pub kind: CommandKind,
    /// English description; used for MCP and as a fallback in the UI.
    pub description: &'static str,
    pub params_schema: Value,
    pub result_schema: Value,
}

pub trait Command: Send + Sync {
    fn info(&self) -> CommandInfo;
    fn run(&self, ctx: &mut Ctx, params: Value) -> Result<Value, CoreError>;
}

#[derive(Default)]
pub struct Registry {
    commands: BTreeMap<&'static str, Box<dyn Command>>,
}

impl Registry {
    /// Registers a command. Panics on a duplicate id: that is a programming error.
    pub fn register(&mut self, cmd: Box<dyn Command>) {
        let id = cmd.info().id;
        assert!(
            self.commands.insert(id, cmd).is_none(),
            "duplicate command id `{id}`"
        );
    }

    pub fn get(&self, id: &str) -> Option<&dyn Command> {
        self.commands.get(id).map(|c| c.as_ref())
    }

    /// All commands, sorted by id.
    pub fn list(&self) -> Vec<CommandInfo> {
        self.commands.values().map(|c| c.info()).collect()
    }
}

type Handler<P, R> = fn(&mut Ctx, P) -> Result<R, CoreError>;

/// A command with typed parameters and result; schemas are derived from the types.
pub struct TypedCommand<P, R> {
    id: &'static str,
    kind: CommandKind,
    description: &'static str,
    handler: Handler<P, R>,
    _types: PhantomData<fn(P) -> R>,
}

impl<P, R> TypedCommand<P, R>
where
    P: DeserializeOwned + JsonSchema + 'static,
    R: Serialize + JsonSchema + 'static,
{
    pub fn boxed(
        id: &'static str,
        kind: CommandKind,
        description: &'static str,
        handler: Handler<P, R>,
    ) -> Box<dyn Command> {
        Box::new(Self {
            id,
            kind,
            description,
            handler,
            _types: PhantomData,
        })
    }
}

impl<P, R> Command for TypedCommand<P, R>
where
    P: DeserializeOwned + JsonSchema + 'static,
    R: Serialize + JsonSchema + 'static,
{
    fn info(&self) -> CommandInfo {
        CommandInfo {
            id: self.id,
            kind: self.kind,
            description: self.description,
            params_schema: schema_value(schemars::schema_for!(P)),
            result_schema: schema_value(schemars::schema_for!(R)),
        }
    }

    fn run(&self, ctx: &mut Ctx, params: Value) -> Result<Value, CoreError> {
        let p: P = serde_json::from_value(params)
            .map_err(|e| CoreError::new(ErrorCode::InvalidParams, format!("{}: {e}", self.id)))?;
        let r = (self.handler)(ctx, p)?;
        Ok(serde_json::to_value(r).expect("command results always serialize"))
    }
}

fn schema_value(s: schemars::Schema) -> Value {
    s.to_value()
}
