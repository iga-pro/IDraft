//! Moving the open project, with its undo history, from one engine to
//! another: a background IDraft hands its work to the window.

mod common;

use common::engine_with_project;
use idraft_core::ErrorCode;
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use serde_json::json;

fn agent(name: &str) -> Origin {
    Origin::Agent {
        session: name.to_string(),
    }
}

#[test]
fn session_moves_with_its_history() {
    let mut from = engine_with_project("Board");
    from.execute(
        "project_set_name",
        json!({"name": "Shield"}),
        agent("claude-desktop"),
    )
    .unwrap();
    from.execute(
        "project_set_name",
        json!({"name": "Shield 2"}),
        agent("claude-desktop"),
    )
    .unwrap();
    from.execute("undo", json!({}), agent("claude-desktop"))
        .unwrap();
    let before = from.state();

    let snapshot = from.export_session();
    let mut to = Engine::new();
    to.import_session(snapshot).unwrap();

    let after = to.state();
    assert_eq!(after.project, before.project);
    assert_eq!(after.undo_label, before.undo_label);
    assert_eq!(after.undo_origin, Some(agent("claude-desktop")));
    assert_eq!(after.redo_label, before.redo_label);
    assert!(after.project.as_ref().unwrap().dirty);
    // The history keeps working in the new engine.
    to.execute("redo", json!({}), Origin::Human).unwrap();
    assert_eq!(to.state().project.unwrap().name, "Shield 2");
    to.execute("undo", json!({}), Origin::Human).unwrap();
    to.execute("undo", json!({}), Origin::Human).unwrap();
    assert_eq!(to.state().project.unwrap().name, "Board");
    // Agent steps can still be reverted as a whole.
    to.execute("redo", json!({}), Origin::Human).unwrap();
    to.execute("agent_changes_revert", json!({}), Origin::Human)
        .unwrap();
    assert_eq!(to.state().project.unwrap().name, "Board");
}

#[test]
fn export_rolls_back_an_open_step() {
    let mut from = engine_with_project("Board");
    from.execute("begin_transaction", json!({"label": "half"}), agent("a"))
        .unwrap();
    from.execute("project_set_name", json!({"name": "Half"}), agent("a"))
        .unwrap();
    let snapshot = from.export_session();
    let mut to = Engine::new();
    to.import_session(snapshot).unwrap();
    let s = to.state();
    assert!(!s.transaction_open);
    assert_eq!(s.project.unwrap().name, "Board");
}

#[test]
fn import_refuses_to_replace_an_open_project() {
    let snapshot = engine_with_project("Theirs").export_session();
    let mut to = engine_with_project("Mine");
    let err = to.import_session(snapshot).unwrap_err();
    assert_eq!(err.code, ErrorCode::Busy);
    assert_eq!(to.state().project.unwrap().name, "Mine");
}

#[test]
fn import_rejects_garbage() {
    let mut to = Engine::new();
    assert!(to.import_session(json!({"nope": 1})).is_err());
    assert!(to.state().project.is_none());
}
