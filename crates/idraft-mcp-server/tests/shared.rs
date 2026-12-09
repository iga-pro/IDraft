use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use idraft_core::ErrorCode;
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use idraft_mcp_server::{EngineEvent, SharedEngine};
use serde_json::json;

fn agent(name: &str) -> Origin {
    Origin::Agent {
        session: name.into(),
    }
}

fn engine() -> SharedEngine {
    let e = SharedEngine::new(Engine::new());
    e.execute("project_new", json!({"name": "Board"}), Origin::Human)
        .unwrap();
    e
}

fn collect(e: &SharedEngine) -> Arc<Mutex<Vec<EngineEvent>>> {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    e.subscribe(move |ev| sink.lock().unwrap().push(ev.clone()));
    events
}

#[test]
fn event_fires_for_every_origin() {
    let e = engine();
    let events = collect(&e);
    e.execute("project_set_name", json!({"name": "H"}), Origin::Human)
        .unwrap();
    e.execute(
        "project_set_name",
        json!({"name": "A"}),
        agent("claude-code"),
    )
    .unwrap();
    let events = events.lock().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].origin, Origin::Human);
    assert_eq!(events[1].origin, agent("claude-code"));
    assert_eq!(events[1].command, "project_set_name");
    assert!(events[1].ok);
    assert_eq!(events[1].state.project.as_ref().unwrap().name, "A");
    assert!(!events[1].changed.is_empty());
}

#[test]
fn failed_command_event_carries_error() {
    let e = engine();
    let events = collect(&e);
    let err = e
        .execute("project_set_name", json!({"name": ""}), agent("cursor"))
        .unwrap_err();
    let events = events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert!(!events[0].ok);
    assert_eq!(events[0].error.as_ref().unwrap().code, err.code);
}

#[test]
fn agent_calls_are_recorded_in_activity() {
    let e = engine();
    e.execute(
        "project_set_name",
        json!({"name": "A"}),
        agent("claude-code"),
    )
    .unwrap();
    e.execute("nope", json!({}), agent("claude-code"))
        .unwrap_err();
    e.execute("project_info", json!({}), Origin::Human).unwrap();
    let recent = e.activity().recent();
    assert_eq!(recent.len(), 2, "human calls are not agent activity");
    assert_eq!(recent[0].client, "claude-code");
    assert_eq!(recent[0].tool, "project_set_name");
    assert_eq!(recent[0].params, json!({"name": "A"}));
    assert!(recent[0].ok);
    assert_eq!(recent[1].error_code.as_deref(), Some("unknown_command"));
}

#[test]
fn activity_keeps_last_200() {
    let e = engine();
    for i in 0..205 {
        e.execute(
            "project_set_name",
            json!({"name": format!("n{i}")}),
            agent("a"),
        )
        .unwrap();
    }
    let recent = e.activity().recent();
    assert_eq!(recent.len(), 200);
    assert_eq!(recent.last().unwrap().params, json!({"name": "n204"}));
    assert_eq!(recent[0].params, json!({"name": "n5"}));
}

#[test]
fn presence_expires_after_120s() {
    let e = engine();
    e.execute("project_info", json!({}), agent("claude-code"))
        .unwrap();
    let now = SystemTime::now();
    let clients = e.activity().clients(now);
    assert_eq!(clients.len(), 1);
    assert!(clients[0].connected);
    let later = e.activity().clients(now + Duration::from_secs(121));
    assert!(!later[0].connected);
}

#[test]
fn watchdog_aborts_idle_agent_transaction_after_300s() {
    let e = engine();
    let a = agent("claude-code");
    e.execute("begin_transaction", json!({"label": "x"}), a.clone())
        .unwrap();
    e.execute("project_set_name", json!({"name": "Half"}), a.clone())
        .unwrap();
    let events = collect(&e);

    e.watchdog_tick(Instant::now() + Duration::from_secs(299));
    assert!(e.state().transaction_open);

    e.watchdog_tick(Instant::now() + Duration::from_secs(301));
    let s = e.state();
    assert!(!s.transaction_open);
    assert_eq!(s.project.unwrap().name, "Board");
    assert_eq!(events.lock().unwrap().len(), 1);
    assert_eq!(
        e.execute("project_info", json!({}), a).unwrap_err().code,
        ErrorCode::TransactionAborted
    );
}

#[test]
fn watchdog_leaves_human_transaction() {
    let e = engine();
    e.execute("begin_transaction", json!({"label": "x"}), Origin::Human)
        .unwrap();
    e.watchdog_tick(Instant::now() + Duration::from_secs(10_000));
    assert!(e.state().transaction_open);
}

#[test]
fn abort_by_person_notifies_listeners() {
    let e = engine();
    e.execute("begin_transaction", json!({"label": "x"}), agent("a"))
        .unwrap();
    let events = collect(&e);
    e.abort_transaction().unwrap();
    let events = events.lock().unwrap();
    assert_eq!(events[0].command, "abort_transaction");
    assert_eq!(events[0].origin, Origin::Human);
    assert!(!events[0].state.transaction_open);
}

#[test]
fn agent_events_carry_their_activity_entry() {
    let shared = SharedEngine::new(Engine::new());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    shared.subscribe(move |e| sink.lock().unwrap().push(e.activity.clone()));
    let agent = Origin::Agent {
        session: "claude-code".into(),
    };
    let _ = shared.execute("project_new", json!({"name": "a"}), agent);
    let _ = shared.execute("project_new", json!({"name": "b"}), Origin::Human);
    let seen = seen.lock().unwrap();
    let entry = seen[0].as_ref().expect("agent event has an entry");
    assert_eq!(entry.client, "claude-code");
    assert_eq!(entry.tool, "project_new");
    assert!(entry.at_ms > 0);
    assert_eq!(seen[1], None);
}

#[test]
fn handed_over_engine_refuses_later_commands() {
    let e = engine();
    let session = e.hand_over();
    assert!(session.is_object());
    let err = e
        .execute(
            "project_set_name",
            json!({"name": "Late"}),
            agent("claude-code"),
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Busy);
}
