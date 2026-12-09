use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Empty, NoParams};
use crate::engine::{Ctx, no_project};
use crate::error::CoreError;
use crate::registry::{CommandKind, Registry, TypedCommand};

#[derive(Debug, Serialize, JsonSchema)]
pub struct StepResult {
    /// Label of the step that was undone or redone.
    pub label: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BeginParams {
    /// Shown in the history as the name of the whole step.
    pub label: String,
}

fn undo(ctx: &mut Ctx, _: NoParams) -> Result<StepResult, CoreError> {
    let doc = ctx.session.doc.as_mut().ok_or_else(no_project)?;
    let t = ctx.session.history.undo(doc)?;
    let label = t.label.clone();
    ctx.touched
        .extend(t.changes.iter().map(|c| c.target.clone()));
    Ok(StepResult { label })
}

fn redo(ctx: &mut Ctx, _: NoParams) -> Result<StepResult, CoreError> {
    let doc = ctx.session.doc.as_mut().ok_or_else(no_project)?;
    let t = ctx.session.history.redo(doc)?;
    let label = t.label.clone();
    ctx.touched
        .extend(t.changes.iter().map(|c| c.target.clone()));
    Ok(StepResult { label })
}

fn begin(ctx: &mut Ctx, p: BeginParams) -> Result<Empty, CoreError> {
    ctx.doc()?;
    let origin = ctx.origin().clone();
    ctx.session.history.begin(&p.label, origin)?;
    Ok(Empty {})
}

fn commit(ctx: &mut Ctx, _: NoParams) -> Result<Empty, CoreError> {
    ctx.session.history.commit()?;
    Ok(Empty {})
}

fn rollback(ctx: &mut Ctx, _: NoParams) -> Result<Empty, CoreError> {
    let doc = ctx.session.doc.as_mut().ok_or_else(no_project)?;
    let targets = ctx.session.history.rollback(doc)?;
    ctx.touched.extend(targets);
    Ok(Empty {})
}

pub(crate) fn register(r: &mut Registry) {
    use CommandKind::History;
    r.register(TypedCommand::boxed(
        "undo",
        History,
        "Undo the last step.",
        undo,
    ));
    r.register(TypedCommand::boxed(
        "redo",
        History,
        "Redo the last undone step.",
        redo,
    ));
    r.register(TypedCommand::boxed(
        "begin_transaction",
        History,
        "Start grouping the following commands into one undo step named `label`.",
        begin,
    ));
    r.register(TypedCommand::boxed(
        "commit_transaction",
        History,
        "Finish the open transaction; its commands become one undo step.",
        commit,
    ));
    r.register(TypedCommand::boxed(
        "rollback_transaction",
        History,
        "Discard every change made since begin_transaction.",
        rollback,
    ));
}
