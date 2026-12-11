mod common;

use common::{engine_with_project, run};
use idraft_core::ErrorCode;
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use serde_json::json;

fn agent(name: &str) -> Origin {
    Origin::Agent {
        session: name.to_string(),
    }
}

fn name(e: &Engine) -> String {
    e.state().project.unwrap().name
}

#[test]
fn busy_when_other_origin_has_open_transaction() {
    let mut e = engine_with_project("Board");
    e.execute(
        "begin_transaction",
        json!({"label": "work"}),
        agent("claude-code"),
    )
    .unwrap();
    e.execute(
        "project_set_name",
        json!({"name": "By agent"}),
        agent("claude-code"),
    )
    .unwrap();

    let err = e
        .execute(
            "project_set_name",
            json!({"name": "By human"}),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Busy);
    assert!(err.message.contains("claude-code"), "{}", err.message);
    let err = e.execute("undo", json!({}), agent("cursor")).unwrap_err();
    assert_eq!(err.code, ErrorCode::Busy);
    assert_eq!(name(&e), "By agent");

    e.execute("commit_transaction", json!({}), agent("claude-code"))
        .unwrap();
    run(&mut e, "project_set_name", json!({"name": "By human"}));
    assert_eq!(name(&e), "By human");
}

#[test]
fn window_reads_during_agent_step() {
    // The window draws what an agent is doing while its step is still open;
    // only changes wait for the step to end.
    let mut e = engine_with_project("Board");
    let a = agent("claude-code");
    e.execute("begin_transaction", json!({"label": "work"}), a.clone())
        .unwrap();
    e.execute("project_set_name", json!({"name": "By agent"}), a.clone())
        .unwrap();
    e.execute("sch_add_sheet", json!({"name": "Power"}), a.clone())
        .unwrap();

    let info = e
        .execute("project_info", json!({}), Origin::Human)
        .unwrap()
        .result;
    assert_eq!(info["name"], "By agent");
    let sheets = e
        .execute("sch_list_sheets", json!({}), Origin::Human)
        .unwrap()
        .result;
    assert!(sheets.to_string().contains("Power"), "{sheets}");

    let err = e
        .execute(
            "project_set_name",
            json!({"name": "By human"}),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Busy);
    let err = e
        .execute("project_info", json!({}), agent("cursor"))
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Busy);
}

#[test]
fn human_transaction_makes_agents_busy() {
    let mut e = engine_with_project("Board");
    run(&mut e, "begin_transaction", json!({"label": "mine"}));
    let err = e
        .execute("project_info", json!({}), agent("codex"))
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Busy);
    assert!(err.message.contains("person"), "{}", err.message);
}

#[test]
fn abort_rolls_back_and_tells_agent_once() {
    let mut e = engine_with_project("Board");
    let a = agent("claude-code");
    e.execute("begin_transaction", json!({"label": "work"}), a.clone())
        .unwrap();
    e.execute("project_set_name", json!({"name": "Half done"}), a.clone())
        .unwrap();

    let touched = e.abort_transaction().unwrap();
    assert!(!touched.is_empty());
    assert_eq!(name(&e), "Board");
    assert!(!e.state().transaction_open);

    // Another agent is not affected.
    e.execute("project_info", json!({}), agent("cursor"))
        .unwrap();
    let err = e
        .execute("project_set_name", json!({"name": "Again"}), a.clone())
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::TransactionAborted);
    assert_eq!(name(&e), "Board");
    e.execute("project_set_name", json!({"name": "Again"}), a)
        .unwrap();
    assert_eq!(name(&e), "Again");
}

#[test]
fn abort_without_transaction_fails() {
    let mut e = engine_with_project("Board");
    assert_eq!(
        e.abort_transaction().unwrap_err().code,
        ErrorCode::NoTransaction
    );
}

#[test]
fn agent_cannot_discard_unsaved_work() {
    let mut e = engine_with_project("Board");
    run(&mut e, "project_set_name", json!({"name": "Edited"}));
    assert!(e.state().project.unwrap().dirty);

    for (id, params) in [
        ("project_new", json!({"name": "Other"})),
        ("project_open", json!({"path": "/nonexistent/x.idraft"})),
    ] {
        let err = e.execute(id, params, agent("claude-code")).unwrap_err();
        assert_eq!(err.code, ErrorCode::UnsavedChanges, "{id}");
        assert!(err.message.contains("project_save"), "{}", err.message);
    }
    assert_eq!(name(&e), "Edited");

    // The person decides for themselves (the UI asks first).
    run(&mut e, "project_new", json!({"name": "Other"}));
    assert_eq!(name(&e), "Other");
}

#[test]
fn agent_may_replace_a_clean_project() {
    let mut e = engine_with_project("Board");
    e.execute(
        "project_new",
        json!({"name": "Fresh"}),
        agent("claude-code"),
    )
    .unwrap();
    assert_eq!(name(&e), "Fresh");
}

#[test]
fn state_reports_owner_and_step_origins() {
    let mut e = engine_with_project("Board");
    let a = agent("claude-code");
    e.execute("project_set_name", json!({"name": "A"}), a.clone())
        .unwrap();
    let s = e.state();
    assert_eq!(s.undo_origin, Some(a.clone()));
    assert_eq!(s.redo_origin, None);
    assert_eq!(s.transaction_owner, None);

    run(&mut e, "undo", json!({}));
    let s = e.state();
    assert_eq!(s.redo_origin, Some(a.clone()));
    assert_eq!(s.undo_origin, None);

    e.execute("begin_transaction", json!({"label": "x"}), a.clone())
        .unwrap();
    assert_eq!(e.state().transaction_owner, Some(a));
}

#[test]
fn error_code_all_includes_new_codes() {
    for (code, wire) in [
        (ErrorCode::Busy, "busy"),
        (ErrorCode::TransactionAborted, "transaction_aborted"),
        (ErrorCode::UnsavedChanges, "unsaved_changes"),
    ] {
        assert!(ErrorCode::ALL.contains(&code));
        assert_eq!(code.as_str(), wire);
    }
}
