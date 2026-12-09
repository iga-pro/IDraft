use std::collections::BTreeSet;

use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use idraft_mcp_server::{IdraftServer, SharedEngine};
use rmcp::ServiceExt;
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation,
    ReadResourceRequestParams, ResourceContents,
};
use rmcp::service::{RoleClient, RunningService};
use serde_json::{Value, json};

type Client = RunningService<RoleClient, ClientConfig>;

async fn connect() -> (Client, SharedEngine) {
    let engine = SharedEngine::new(Engine::new());
    let (server_t, client_t) = tokio::io::duplex(1 << 16);
    let server = IdraftServer::new(engine.clone());
    tokio::spawn(async move {
        let running = server.serve(server_t).await.expect("server starts");
        let _ = running.waiting().await;
    });
    let client = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("test-agent", "1.0.0"),
    )
    .serve(client_t)
    .await
    .expect("client connects");
    (client, engine)
}

async fn call(client: &Client, name: &str, args: Value) -> CallToolResult {
    let args = args.as_object().cloned().unwrap_or_default();
    client
        .call_tool(CallToolRequestParams::new(name.to_string()).with_arguments(args))
        .await
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

async fn call_ok(client: &Client, name: &str, args: Value) -> Value {
    let r = call(client, name, args).await;
    assert_eq!(r.is_error, Some(false), "{name}: {:?}", r.content);
    let s = r.structured_content.expect("structured content");
    assert!(
        s.get("result").is_some() && s.get("state").is_some(),
        "{name}: {s}"
    );
    assert!(s["changed"].is_array(), "{name}: {s}");
    s
}

#[tokio::test]
async fn tools_match_registry_exactly() {
    let (client, engine) = connect().await;
    let tools = client.list_all_tools().await.unwrap();
    let commands = engine.commands();
    assert_eq!(tools.len(), commands.len());
    for c in commands {
        let t = tools
            .iter()
            .find(|t| t.name == c.id)
            .unwrap_or_else(|| panic!("{}", c.id));
        assert_eq!(t.description.as_deref(), Some(c.description));
        assert_eq!(
            Value::Object((*t.input_schema).clone()),
            c.params_schema,
            "{}",
            c.id
        );
        let ann = t.annotations.as_ref().expect("annotations");
        match c.id {
            "project_new" | "project_open" => assert_eq!(ann.destructive_hint, Some(true)),
            _ if c.kind == idraft_core::engine::CommandKind::Query => {
                assert_eq!(ann.read_only_hint, Some(true), "{}", c.id)
            }
            _ => assert_eq!(ann.destructive_hint, Some(false), "{}", c.id),
        }
    }
}

#[tokio::test]
async fn every_tool_callable() {
    let (client, engine) = connect().await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("board.idraft");
    let file = file.to_string_lossy();
    let calls = [
        ("project_new", json!({"name": "Board"})),
        ("project_info", json!({})),
        ("project_set_name", json!({"name": "Agent board"})),
        ("project_save", json!({"path": file})),
        ("begin_transaction", json!({"label": "group"})),
        ("project_set_name", json!({"name": "In a group"})),
        ("commit_transaction", json!({})),
        ("begin_transaction", json!({"label": "dropped"})),
        ("rollback_transaction", json!({})),
        ("undo", json!({})),
        ("redo", json!({})),
        ("agent_changes_summary", json!({})),
        ("agent_changes_revert", json!({})),
        ("project_save", json!({})),
        ("project_open", json!({"path": file})),
    ];
    let mut called = BTreeSet::new();
    for (name, args) in calls {
        call_ok(&client, name, args).await;
        called.insert(name);
    }
    let all: BTreeSet<_> = engine.commands().into_iter().map(|c| c.id).collect();
    assert_eq!(called, all, "every registry command must be exercised here");
    assert_eq!(engine.state().project.unwrap().name, "Board");
}

#[tokio::test]
async fn invalid_params_is_tool_error_with_code() {
    let (client, _) = connect().await;
    call_ok(&client, "project_new", json!({})).await;
    let r = call(&client, "project_set_name", json!({})).await;
    assert_eq!(r.is_error, Some(true));
    let s = r.structured_content.unwrap();
    assert_eq!(s["code"], "invalid_params");
    assert!(s["message"].as_str().unwrap().len() > 5);
}

#[tokio::test]
async fn unknown_tool_is_protocol_error() {
    let (client, _) = connect().await;
    let r = client
        .call_tool(CallToolRequestParams::new("no_such_tool"))
        .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn tool_call_is_agent_origin_named_after_client() {
    let (client, engine) = connect().await;
    call_ok(&client, "project_new", json!({})).await;
    call_ok(&client, "project_set_name", json!({"name": "X"})).await;
    assert_eq!(
        engine.state().undo_origin,
        Some(Origin::Agent {
            session: "test-agent".into()
        })
    );
    assert_eq!(
        engine.activity().recent().last().unwrap().client,
        "test-agent"
    );
}

fn text_of(contents: &[ResourceContents]) -> String {
    match &contents[0] {
        ResourceContents::TextResourceContents { text, .. } => text.clone(),
        other => panic!("not text: {other:?}"),
    }
}

#[tokio::test]
async fn resources_listed_and_readable() {
    let (client, _) = connect().await;
    let uris: BTreeSet<_> = client
        .list_all_resources()
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.uri.clone())
        .collect();
    assert!(uris.contains("idraft://project/state"));
    assert!(uris.contains("idraft://docs/getting-started-for-agents"));

    call_ok(&client, "project_new", json!({"name": "Seen"})).await;
    let r = client
        .read_resource(ReadResourceRequestParams::new("idraft://project/state"))
        .await
        .unwrap();
    let state: Value = serde_json::from_str(&text_of(&r.contents)).unwrap();
    assert_eq!(state["project"]["name"], "Seen");

    let missing = client
        .read_resource(ReadResourceRequestParams::new("idraft://nope"))
        .await;
    assert!(missing.is_err());
}

#[tokio::test]
async fn getting_started_resource_matches_file() {
    let (client, _) = connect().await;
    let r = client
        .read_resource(ReadResourceRequestParams::new(
            "idraft://docs/getting-started-for-agents",
        ))
        .await
        .unwrap();
    let file = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/agents/getting-started.md"
    ))
    .unwrap();
    assert_eq!(text_of(&r.contents), file);
}
