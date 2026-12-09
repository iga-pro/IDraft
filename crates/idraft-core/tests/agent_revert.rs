mod common;

use common::{engine_with_project, run};
use idraft_core::ErrorCode;
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use serde_json::{Value, json};

fn agent() -> Origin {
    Origin::Agent {
        session: "claude-code".into(),
    }
}

fn name(e: &Engine) -> String {
    e.state().project.unwrap().name
}

fn as_agent(e: &mut Engine, id: &str, params: Value) -> Value {
    e.execute(id, params, agent()).unwrap().result
}

#[test]
fn summary_lists_agent_targets() {
    let mut e = engine_with_project("Board");
    as_agent(&mut e, "project_set_name", json!({"name": "A1"}));
    as_agent(&mut e, "project_set_name", json!({"name": "A2"}));
    let s = run(&mut e, "agent_changes_summary", json!({}));
    assert_eq!(s["steps"], 2);
    assert_eq!(s["targets"], json!([{"kind": "meta"}]));
    assert_eq!(s["conflicts"], json!([]));
}

#[test]
fn revert_restores_pre_agent_values_as_one_step() {
    let mut e = engine_with_project("Board");
    as_agent(&mut e, "project_set_name", json!({"name": "A1"}));
    as_agent(&mut e, "project_set_name", json!({"name": "A2"}));

    let r = run(&mut e, "agent_changes_revert", json!({}));
    assert_eq!(r, json!({"reverted": 1, "skipped": 0}));
    assert_eq!(name(&e), "Board");
    let s = e.state();
    assert_eq!(s.undo_label.as_deref(), Some("agent_changes_revert"));
    assert_eq!(s.undo_origin, Some(Origin::Human));

    // The revert itself is one ordinary undo step.
    run(&mut e, "undo", json!({}));
    assert_eq!(name(&e), "A2");
}

#[test]
fn human_edit_after_agent_is_a_conflict_and_is_skipped() {
    let mut e = engine_with_project("Board");
    as_agent(&mut e, "project_set_name", json!({"name": "Agent"}));
    run(&mut e, "project_set_name", json!({"name": "Person"}));

    let s = run(&mut e, "agent_changes_summary", json!({}));
    assert_eq!(s["conflicts"], json!([{"kind": "meta"}]));

    let r = run(&mut e, "agent_changes_revert", json!({}));
    assert_eq!(r, json!({"reverted": 0, "skipped": 1}));
    assert_eq!(name(&e), "Person");
    // Nothing changed, so no undo step was added.
    assert_eq!(e.state().undo_origin, Some(Origin::Human));
    assert_eq!(e.state().undo_label.as_deref(), Some("project_set_name"));
}

#[test]
fn include_conflicts_overwrites_human_edit() {
    let mut e = engine_with_project("Board");
    as_agent(&mut e, "project_set_name", json!({"name": "Agent"}));
    run(&mut e, "project_set_name", json!({"name": "Person"}));
    let r = run(
        &mut e,
        "agent_changes_revert",
        json!({"include_conflicts": true}),
    );
    assert_eq!(r, json!({"reverted": 1, "skipped": 0}));
    assert_eq!(name(&e), "Board");
}

#[test]
fn human_edit_before_agent_is_not_a_conflict() {
    let mut e = engine_with_project("Board");
    run(&mut e, "project_set_name", json!({"name": "Person"}));
    as_agent(&mut e, "project_set_name", json!({"name": "Agent"}));
    let r = run(&mut e, "agent_changes_revert", json!({}));
    assert_eq!(r, json!({"reverted": 1, "skipped": 0}));
    assert_eq!(name(&e), "Person");
}

#[test]
fn human_only_history_has_nothing_to_revert() {
    let mut e = engine_with_project("Board");
    run(&mut e, "project_set_name", json!({"name": "Person"}));
    let err = e
        .execute("agent_changes_revert", json!({}), Origin::Human)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NothingToUndo);
    assert_eq!(
        run(&mut e, "agent_changes_summary", json!({})),
        json!({"steps": 0, "targets": [], "conflicts": []})
    );
}

#[test]
fn undone_agent_steps_are_not_reverted_again() {
    let mut e = engine_with_project("Board");
    as_agent(&mut e, "project_set_name", json!({"name": "Agent"}));
    run(&mut e, "undo", json!({}));
    assert_eq!(run(&mut e, "agent_changes_summary", json!({}))["steps"], 0);
}
