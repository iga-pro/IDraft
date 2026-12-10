use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use idraft_core::library::{
    FootprintDetails, JobId, JobStatus, LibraryApi, LibraryOverview, ModelFetch, SearchRequest,
    SearchResponse, SourceId, SymbolDetails,
};
use idraft_core::{CoreError, ErrorCode};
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
    connect_with(Engine::new()).await
}

async fn connect_with(engine: Engine) -> (Client, SharedEngine) {
    let engine = SharedEngine::new(engine);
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
            _ if matches!(
                c.kind,
                idraft_core::engine::CommandKind::Query
                    | idraft_core::engine::CommandKind::LibraryQuery
            ) =>
            {
                assert_eq!(ann.read_only_hint, Some(true), "{}", c.id)
            }
            _ => assert_eq!(ann.destructive_hint, Some(false), "{}", c.id),
        }
    }
}

#[tokio::test]
async fn every_tool_callable() {
    let (client, engine) =
        connect_with(Engine::new().with_library(Arc::new(PartsLib::new()))).await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("board.idraft");
    let file = file.to_string_lossy();
    let calls = [
        (
            "import_kicad_schematic",
            json!({"path": concat!(env!("CARGO_MANIFEST_DIR"), "/../idraft-kicad/tests/fixtures/sch/root.kicad_sch")}),
        ),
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
    let mut sch = |name: &'static str| {
        called.insert(name);
        name
    };
    let r = call_ok(
        &client,
        sch("sch_add_symbol"),
        json!({"lib_id": "Basic:R", "at": [50.8, 50.8]}),
    )
    .await;
    let id = r["result"]["id"].clone();
    let steps = [
        (
            sch("sch_add_power"),
            json!({"name": "GND", "at": [50.8, 63.5]}),
        ),
        (
            sch("sch_set_property"),
            json!({"id": id, "key": "Value", "value": "10k"}),
        ),
        (
            sch("sch_add_wire"),
            json!({"points": [[50.8, 46.99], [50.8, 38.1]]}),
        ),
        (sch("sch_move"), json!({"ids": [id], "delta": [2.54, 0]})),
        (sch("sch_rotate"), json!({"ids": [id], "angle": 90})),
        (sch("sch_mirror"), json!({"ids": [id], "axis": "y"})),
        (sch("sch_list_sheets"), json!({})),
        (sch("sch_get_netlist"), json!({})),
        (sch("sch_annotate"), json!({"scope": "all"})),
        (
            sch("view_screenshot_2d"),
            json!({"width": 64, "height": 48}),
        ),
        (sch("view_highlight"), json!({"ids": [id]})),
        (
            sch("export_pdf"),
            json!({"path": dir.path().join("s.pdf").to_string_lossy()}),
        ),
        (
            sch("export_svg"),
            json!({"path": dir.path().join("s.svg").to_string_lossy()}),
        ),
        (sch("run_erc"), json!({})),
        (sch("get_violations"), json!({})),
        (
            sch("erc_set_rules"),
            json!({"levels": {"missing_footprint": "error"},
                   "matrix": [{"a": "output", "b": "output", "level": "warning"}]}),
        ),
        (
            sch("sch_connect"),
            json!({"from": {"id": id, "pin": "1"}, "to": {"id": id, "pin": "2"}}),
        ),
        (sch("sch_update_symbols"), json!({"apply": false})),
        (
            sch("sch_add_bus"),
            json!({"points": [[0, 20.32], [20.32, 20.32]]}),
        ),
        (
            sch("sch_add_bus_entry"),
            json!({"at": [5.08, 20.32], "direction": "down_right"}),
        ),
        (sch("sch_add_junction"), json!({"at": [50.8, 40.64]})),
        (sch("sch_add_no_connect"), json!({"at": [30.48, 30.48]})),
        (
            sch("sch_add_text"),
            json!({"text": "Note", "at": [60.96, 10.16]}),
        ),
    ];
    for (name, args) in steps {
        call_ok(&client, name, args).await;
    }
    let report = call_ok(&client, "run_erc", json!({})).await;
    let vid = report["result"]["violations"][0]["id"].clone();
    assert!(vid.is_string(), "{report}");
    for (name, args) in [
        (sch("explain_violation"), json!({ "id": vid })),
        (sch("erc_exclude"), json!({"id": vid, "comment": "test"})),
        (sch("erc_unexclude"), json!({ "id": vid })),
    ] {
        call_ok(&client, name, args).await;
    }
    let s = call_ok(&client, sch("sch_add_sheet"), json!({"name": "Power"})).await;
    let sheet = s["result"]["sheet_id"].clone();
    let l = call_ok(
        &client,
        sch("sch_add_net_label"),
        json!({"kind": "hierarchical", "text": "VIN", "sheet": sheet, "at": [25.4, 25.4]}),
    )
    .await;
    call_ok(
        &client,
        sch("sch_set_label"),
        json!({"id": l["result"]["id"], "text": "VBUS"}),
    )
    .await;
    for (name, args) in [
        (
            sch("sch_rename_sheet"),
            json!({"sheet": sheet, "name": "PSU"}),
        ),
        (sch("sch_set_sheet"), json!({"sheet": sheet, "frame": "A3"})),
        (sch("sch_scene"), json!({"sheet": sheet})),
        (sch("sch_list"), json!({"types": ["symbol"]})),
        (sch("sch_get"), json!({"id": id})),
        (
            sch("sch_query"),
            json!({"sheet": sheet, "at": [25.4, 25.4]}),
        ),
        (sch("sch_attached_wires"), json!({"ids": [id]})),
        (sch("sch_delete"), json!({"ids": [id]})),
        (sch("sch_delete_sheet"), json!({"sheet": sheet})),
    ] {
        call_ok(&client, name, args).await;
    }
    // Library tools need a library service; `library_tools_callable` in the
    // desktop crate's MCP tests calls each of them against a real index.
    let all: BTreeSet<_> = engine
        .commands()
        .into_iter()
        .map(|c| c.id)
        .filter(|id| !id.starts_with("library_"))
        .collect();
    assert_eq!(called, all, "every registry command must be exercised here");
    assert_eq!(engine.state().project.unwrap().name, "Board");
}

#[tokio::test]
async fn screenshot_tool_returns_image_content() {
    let (client, _) = connect_with(Engine::new().with_library(Arc::new(PartsLib::new()))).await;
    call_ok(&client, "project_new", json!({"name": "Shot"})).await;
    call_ok(
        &client,
        "sch_add_symbol",
        json!({"lib_id": "Basic:R", "at": [50.8, 50.8]}),
    )
    .await;
    let r = call(
        &client,
        "view_screenshot_2d",
        json!({"width": 320, "height": 200}),
    )
    .await;
    assert_eq!(r.is_error, Some(false));
    let image = r
        .content
        .iter()
        .find_map(|c| match c {
            rmcp::model::ContentBlock::Image(i) => Some(i.clone()),
            _ => None,
        })
        .expect("an image block");
    assert_eq!(image.mime_type, "image/png");
    use base64::Engine as _;
    let png = base64::engine::general_purpose::STANDARD
        .decode(&image.data)
        .unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    // The rest stays structured, without the picture.
    let s = r.structured_content.unwrap();
    assert!(s["result"].get("image").is_none());
    assert_eq!(s["result"]["width"], 320);
    assert!(s["result"]["sheet"].is_string());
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

#[tokio::test]
async fn library_tool_annotations() {
    let (client, _) = connect().await;
    let tools = client.list_all_tools().await.unwrap();
    let ann = |name: &str| {
        tools
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("{name}"))
            .annotations
            .clone()
            .unwrap()
    };
    for name in [
        "library_list",
        "library_job",
        "library_search",
        "library_get_symbol",
        "library_get_footprint",
    ] {
        assert_eq!(ann(name).read_only_hint, Some(true), "{name}");
        assert_eq!(ann(name).open_world_hint, Some(false), "{name}");
    }
    let remove = ann("library_remove");
    assert_eq!(remove.idempotent_hint, Some(true));
    assert_eq!(remove.destructive_hint, Some(false));
    for name in ["library_install_official", "library_fetch_model"] {
        assert_eq!(ann(name).open_world_hint, Some(true), "{name}");
        assert_eq!(ann(name).destructive_hint, Some(false), "{name}");
    }
    assert_eq!(ann("library_add_folder").open_world_hint, Some(false));
}

#[tokio::test]
async fn library_tool_without_service_is_a_tool_error() {
    let (client, _) = connect().await;
    let r = call(&client, "library_search", json!({"query": "R"})).await;
    assert_eq!(r.is_error, Some(true));
    assert_eq!(r.structured_content.unwrap()["code"], "library_unavailable");
}

/// A component library with the hand-written `Basic` symbols of
/// `idraft-kicad`'s fixtures, and their `GND` as `power:GND`.
struct PartsLib {
    symbols: Vec<(String, idraft_kicad::symbol::Symbol)>,
}

impl PartsLib {
    fn new() -> Self {
        let file = idraft_kicad::symbol::parse_symbol_file(include_str!(
            "../../idraft-kicad/tests/fixtures/symbols/Basic.kicad_sym"
        ))
        .unwrap();
        let mut symbols: Vec<_> = file
            .symbols
            .iter()
            .map(|s| (format!("Basic:{}", s.name), s.clone()))
            .collect();
        let gnd = file
            .symbols
            .iter()
            .find(|s| s.name == "GND")
            .unwrap()
            .clone();
        symbols.push(("power:GND".into(), gnd));
        PartsLib { symbols }
    }
}

fn unsupported() -> CoreError {
    CoreError::new(ErrorCode::NotFound, "not in the test library")
}

impl LibraryApi for PartsLib {
    fn list(&self) -> Result<LibraryOverview, CoreError> {
        Ok(LibraryOverview::default())
    }
    fn install_official(&self, _: Option<String>) -> Result<JobId, CoreError> {
        Err(unsupported())
    }
    fn add_folder(&self, _: PathBuf) -> Result<JobId, CoreError> {
        Err(unsupported())
    }
    fn refresh(&self, _: Option<SourceId>) -> Result<JobId, CoreError> {
        Err(unsupported())
    }
    fn remove(&self, _: SourceId) -> Result<(), CoreError> {
        Err(unsupported())
    }
    fn job(&self, _: JobId) -> Result<JobStatus, CoreError> {
        Err(unsupported())
    }
    fn search(&self, _: &SearchRequest) -> Result<SearchResponse, CoreError> {
        Ok(SearchResponse::default())
    }
    fn symbol(&self, id: &str) -> Result<SymbolDetails, CoreError> {
        let (_, symbol) = self
            .symbols
            .iter()
            .find(|(i, _)| i == id)
            .ok_or_else(unsupported)?;
        Ok(SymbolDetails {
            id: id.into(),
            library: id.split_once(':').unwrap().0.into(),
            views: vec![],
            symbol: symbol.clone(),
        })
    }
    fn footprint(&self, _: &str) -> Result<FootprintDetails, CoreError> {
        Err(unsupported())
    }
    fn fetch_model(&self, _: &str) -> Result<ModelFetch, CoreError> {
        Err(unsupported())
    }
}
