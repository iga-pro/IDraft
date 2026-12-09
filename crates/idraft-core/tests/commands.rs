mod common;

use common::{engine_with_project, fixture, run};
use idraft_core::ErrorCode;
use idraft_core::engine::{CommandKind, Engine};
use idraft_core::history::Origin;
use serde_json::json;

#[test]
fn every_command_has_valid_schemas_and_description() {
    let e = Engine::new();
    let cmds = e.commands();
    assert_eq!(cmds.len(), 61);
    for c in cmds {
        assert!(c.params_schema.is_object(), "{} params schema", c.id);
        assert!(c.result_schema.is_object(), "{} result schema", c.id);
        assert!(c.description.len() > 10, "{} description", c.id);
    }
}

#[test]
fn registry_ids_are_snake_case_and_unique() {
    let ids: Vec<_> = Engine::new().commands().into_iter().map(|c| c.id).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len());
    for id in ids {
        assert!(
            id.starts_with(|c: char| c.is_ascii_lowercase())
                && id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "{id}"
        );
    }
}

#[test]
fn builtin_commands_are_registered() {
    let ids: Vec<_> = Engine::new().commands().into_iter().map(|c| c.id).collect();
    for id in [
        "project_new",
        "project_open",
        "project_save",
        "project_info",
        "project_set_name",
        "undo",
        "redo",
        "begin_transaction",
        "commit_transaction",
        "rollback_transaction",
    ] {
        assert!(ids.contains(&id), "missing {id}");
    }
}

#[test]
fn kinds_are_correct() {
    let cmds = Engine::new().commands();
    let kind = |id: &str| cmds.iter().find(|c| c.id == id).unwrap().kind;
    assert_eq!(kind("project_set_name"), CommandKind::Mutating);
    assert_eq!(kind("project_info"), CommandKind::Query);
    assert_eq!(kind("undo"), CommandKind::History);
    assert_eq!(kind("project_open"), CommandKind::File);
}

#[test]
fn unknown_command_errors() {
    let mut e = Engine::new();
    let err = e.execute("nope", json!({}), Origin::Human).unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownCommand);
}

#[test]
fn invalid_params_error() {
    let mut e = engine_with_project("A");
    let err = e
        .execute("project_set_name", json!({ "name": 5 }), Origin::Human)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
    let err = e
        .execute("project_set_name", json!({}), Origin::Human)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
}

#[test]
fn null_params_mean_empty_object() {
    let mut e = engine_with_project("A");
    let info = e
        .execute("project_info", serde_json::Value::Null, Origin::Human)
        .unwrap();
    assert_eq!(info.result["name"], "A");
}

#[test]
fn project_new_defaults_to_untitled() {
    let mut e = Engine::new();
    let info = run(&mut e, "project_new", json!({}));
    assert_eq!(info["name"], "Untitled");
    assert_eq!(info["dirty"], false);
    assert_eq!(info["format_version"], idraft_core::FORMAT_VERSION);
    assert!(info["path"].is_null());
}

#[test]
fn set_name_then_undo_redo() {
    let mut e = engine_with_project("A");
    let out = e
        .execute(
            "project_set_name",
            json!({ "name": "  B  " }),
            Origin::Human,
        )
        .unwrap();
    assert_eq!(out.result["name"], "B");
    assert_eq!(out.changed.len(), 1);
    let st = e.state();
    assert!(st.can_undo);
    assert_eq!(st.undo_label.as_deref(), Some("project_set_name"));
    assert!(st.project.as_ref().unwrap().dirty);
    let u = run(&mut e, "undo", json!({}));
    assert_eq!(u["label"], "project_set_name");
    assert_eq!(e.state().project.unwrap().name, "A");
    run(&mut e, "redo", json!({}));
    assert_eq!(e.state().project.unwrap().name, "B");
}

#[test]
fn undo_reports_changed_targets() {
    let mut e = engine_with_project("A");
    run(&mut e, "project_set_name", json!({ "name": "B" }));
    let out = e.execute("undo", json!({}), Origin::Human).unwrap();
    assert_eq!(out.changed.len(), 1);
}

#[test]
fn set_name_rejects_empty_and_201_chars() {
    let mut e = engine_with_project("A");
    for bad in ["", "   ", &"x".repeat(201)] {
        let err = e
            .execute("project_set_name", json!({ "name": bad }), Origin::Human)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidParams, "{bad:?}");
    }
    let ok = "я".repeat(200);
    run(&mut e, "project_set_name", json!({ "name": ok }));
    assert!(!e.state().project.unwrap().name.is_empty());
}

#[test]
fn mutating_without_project_is_no_project() {
    let mut e = Engine::new();
    for (id, params) in [
        ("project_set_name", json!({ "name": "x" })),
        ("project_info", json!({})),
        ("project_save", json!({})),
    ] {
        let err = e.execute(id, params, Origin::Human).unwrap_err();
        assert_eq!(err.code, ErrorCode::NoProject, "{id}");
    }
}

#[test]
fn unknown_params_are_rejected() {
    let mut e = engine_with_project("A");
    let err = e
        .execute("project_set_name", json!({ "nmae": "x" }), Origin::Human)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
    assert!(err.message.contains("nmae"), "{}", err.message);
}

#[test]
fn failed_command_leaves_document_unchanged() {
    let mut e = engine_with_project("A");
    let before = e.state();
    let _ = e.execute("project_set_name", json!({ "name": "" }), Origin::Human);
    assert_eq!(e.state(), before);
}

#[test]
fn transaction_via_commands_is_one_undo_step() {
    let mut e = engine_with_project("A");
    run(
        &mut e,
        "begin_transaction",
        json!({ "label": "Agent batch" }),
    );
    assert!(e.state().transaction_open);
    run(&mut e, "project_set_name", json!({ "name": "B" }));
    run(&mut e, "project_set_name", json!({ "name": "C" }));
    assert_eq!(
        e.execute("undo", json!({}), Origin::Human)
            .unwrap_err()
            .code,
        ErrorCode::TransactionOpen
    );
    run(&mut e, "commit_transaction", json!({}));
    assert_eq!(e.state().undo_label.as_deref(), Some("Agent batch"));
    run(&mut e, "undo", json!({}));
    assert_eq!(e.state().project.unwrap().name, "A");
}

#[test]
fn rollback_transaction_via_commands() {
    let mut e = engine_with_project("A");
    run(&mut e, "begin_transaction", json!({ "label": "x" }));
    run(&mut e, "project_set_name", json!({ "name": "B" }));
    let out = e
        .execute("rollback_transaction", json!({}), Origin::Human)
        .unwrap();
    assert_eq!(out.changed.len(), 1);
    assert_eq!(e.state().project.unwrap().name, "A");
    assert!(!e.state().can_undo);
}

#[test]
fn new_or_open_refused_while_transaction_open() {
    let mut e = engine_with_project("A");
    run(&mut e, "begin_transaction", json!({ "label": "x" }));
    let err = e
        .execute("project_new", json!({}), Origin::Human)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::TransactionOpen);
}

#[test]
fn save_without_path_is_no_path() {
    let mut e = engine_with_project("A");
    let err = e
        .execute("project_save", json!({}), Origin::Human)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NoPath);
}

#[test]
fn save_then_open_roundtrip_and_clean() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("board.idraft");
    let mut e = engine_with_project("A");
    run(
        &mut e,
        "project_set_name",
        json!({ "name": "Плата 测试 ⚡" }),
    );
    let info = run(&mut e, "project_save", json!({ "path": path }));
    assert_eq!(info["dirty"], false);
    assert_eq!(info["path"], path.to_str().unwrap());
    // second save reuses the stored path
    run(&mut e, "project_save", json!({}));
    let mut e2 = Engine::new();
    let info = run(&mut e2, "project_open", json!({ "path": path }));
    assert_eq!(info["name"], "Плата 测试 ⚡");
    assert_eq!(info["dirty"], false);
    assert!(!e2.state().can_undo);
}

#[test]
fn open_failure_keeps_current_project() {
    let mut e = engine_with_project("Keep me");
    let before = e.state();
    let err = e
        .execute(
            "project_open",
            json!({ "path": fixture("not_json.idraft") }),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidFile);
    let err = e
        .execute(
            "project_open",
            json!({ "path": "/definitely/missing.idraft" }),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Io);
    assert_eq!(e.state(), before);
}

#[test]
fn failed_save_keeps_project_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = engine_with_project("A");
    run(&mut e, "project_set_name", json!({ "name": "B" }));
    let bad = dir.path().join("missing/board.idraft");
    let err = e
        .execute("project_save", json!({ "path": bad }), Origin::Human)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Io);
    let info = e.state().project.unwrap();
    assert!(info.dirty);
    assert!(info.path.is_none());
}
