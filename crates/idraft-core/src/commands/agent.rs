//! Commands about what AI agents did: summary and "revert everything".

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::NoParams;
use crate::engine::{Ctx, no_project};
use crate::error::{CoreError, ErrorCode};
use crate::history::RevertPlan;
use crate::model::{Change, Direction};
use crate::registry::{CommandKind, Registry, TypedCommand};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RevertParams {
    /// Also revert objects the person changed after the agent, losing those
    /// later edits. Default false: such objects are skipped.
    #[serde(default)]
    pub include_conflicts: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RevertResult {
    /// Objects set back to how they were before the agents touched them.
    pub reverted: usize,
    /// Objects left as they are because the person changed them later.
    pub skipped: usize,
}

fn summary(ctx: &mut Ctx, _: NoParams) -> Result<RevertPlan, CoreError> {
    ctx.doc()?;
    Ok(ctx.session.history.agent_revert_plan())
}

fn revert(ctx: &mut Ctx, p: RevertParams) -> Result<RevertResult, CoreError> {
    let edits = ctx.session.history.pre_agent_values();
    let (first, conflicts) = (edits.first, edits.conflicts);
    if first.is_empty() {
        return Err(CoreError::new(
            ErrorCode::NothingToUndo,
            "agents have not changed anything in this project's undo history",
        ));
    }
    let doc = ctx.session.doc.as_mut().ok_or_else(no_project)?;
    let (mut reverted, mut skipped) = (0, 0);
    for (target, pre_agent) in first {
        if conflicts.contains(&target) && !p.include_conflicts {
            skipped += 1;
            continue;
        }
        let current = doc.snapshot(&target);
        if current == pre_agent {
            continue;
        }
        let change = Change {
            target,
            before: current,
            after: pre_agent,
        };
        doc.apply(&change, Direction::Forward)?;
        ctx.changes.push(change);
        reverted += 1;
    }
    Ok(RevertResult { reverted, skipped })
}

pub(crate) fn register(r: &mut Registry) {
    r.register(TypedCommand::boxed(
        "agent_changes_summary",
        CommandKind::Query,
        "List what AI agents changed in the undo history and which of those objects the person changed again afterwards.",
        summary,
    ));
    r.register(TypedCommand::boxed(
        "agent_changes_revert",
        CommandKind::Mutating,
        "Set everything AI agents changed back to how it was before them, as one undo step. Objects the person changed later are skipped unless include_conflicts is true.",
        revert,
    ));
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::engine::Engine;
    use crate::history::Origin;
    use crate::model::{Entity, Recorder};

    #[test]
    fn entity_inserted_by_agent_is_removed() {
        let mut e = Engine::new();
        e.execute("project_new", json!({}), Origin::Human).unwrap();
        let session = &mut e.session;
        let doc = session.doc.as_mut().unwrap();
        let mut rec = Recorder::new(doc);
        let id = rec.insert(Entity::Note { text: "hi".into() });
        let changes = rec.into_changes();
        let agent = Origin::Agent {
            session: "claude-code".into(),
        };
        session.history.record("note_add", agent, changes);

        let out = e
            .execute("agent_changes_revert", json!({}), Origin::Human)
            .unwrap();
        assert_eq!(out.result, json!({"reverted": 1, "skipped": 0}));
        assert!(!e.session.doc.as_ref().unwrap().entities.contains_key(&id));

        e.execute("undo", json!({}), Origin::Human).unwrap();
        assert!(e.session.doc.as_ref().unwrap().entities.contains_key(&id));
    }
}
