//! End to end: an agent, as a real MCP client over HTTP, draws a 3.3 V LDO
//! with an LED, checks it and exports it — the way an AI client would.

use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine as _;
use idraft_core::engine::Engine;
use idraft_core::library::{
    FootprintDetails, JobId, JobStatus, LibraryApi, LibraryOverview, ModelFetch, SearchRequest,
    SearchResponse, SourceId, SymbolDetails,
};
use idraft_core::{CoreError, ErrorCode};
use idraft_kicad::symbol::{Symbol, parse_symbol_file};
use idraft_mcp_server::{McpConfig, SharedEngine, serve};
use rmcp::ServiceExt;
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, ContentBlock,
    Implementation,
};
use rmcp::service::{RoleClient, RunningService};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Value, json};

type Client = RunningService<RoleClient, ClientConfig>;

/// Hand-written symbols (`tests/fixtures/<Library>.kicad_sym`), served by id.
struct FixtureLib {
    symbols: Vec<(String, Symbol)>,
}

impl FixtureLib {
    fn new() -> Self {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut symbols = Vec::new();
        for lib in ["Device", "Regulator_Linear", "Connector", "power"] {
            let text = std::fs::read_to_string(dir.join(format!("{lib}.kicad_sym"))).unwrap();
            for s in parse_symbol_file(&text).unwrap().symbols {
                symbols.push((format!("{lib}:{}", s.name), s));
            }
        }
        FixtureLib { symbols }
    }
}

fn unsupported() -> CoreError {
    CoreError::new(ErrorCode::NotFound, "not in the test library")
}

impl LibraryApi for FixtureLib {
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

async fn call(client: &Client, name: &str, args: Value) -> CallToolResult {
    let args = args.as_object().cloned().unwrap_or_default();
    client
        .call_tool(CallToolRequestParams::new(name.to_string()).with_arguments(args))
        .await
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Calls a tool that must succeed; returns its `result`.
async fn ok(client: &Client, name: &str, args: Value) -> Value {
    let r = call(client, name, args.clone()).await;
    assert_eq!(r.is_error, Some(false), "{name} {args}: {:?}", r.content);
    r.structured_content.expect("structured content")["result"].clone()
}

async fn place(client: &Client, lib_id: &str, at: [f64; 2], value: Option<&str>) -> String {
    let mut args = json!({"lib_id": lib_id, "at": at});
    if let Some(v) = value {
        args["properties"] = json!({"Value": v});
    }
    ok(client, "sch_add_symbol", args).await["id"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn power(client: &Client, name: &str, at: [f64; 2]) -> String {
    ok(client, "sch_add_power", json!({"name": name, "at": at})).await["id"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn wire(client: &Client, a: (&str, &str), b: (&str, &str)) {
    let r = ok(
        client,
        "sch_connect",
        json!({"from": {"id": a.0, "pin": a.1}, "to": {"id": b.0, "pin": b.1}}),
    )
    .await;
    // Everything here has room for a wire: no label fallbacks.
    assert!(r["via_labels"].is_null(), "{a:?} → {b:?}: {r}");
}

/// The pins of the net that holds `pin` (`"U1.3"`), as `REF.PIN`, sorted.
fn net_of(netlist: &Value, pin: &str) -> (String, Vec<String>) {
    let (r, p) = pin.split_once('.').unwrap();
    let net = netlist["nets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| {
            n["pins"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x["reference"] == r && x["pin"] == p)
        })
        .unwrap_or_else(|| panic!("no net holds {pin}: {netlist}"));
    let mut pins: Vec<String> = net["pins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            format!(
                "{}.{}",
                x["reference"].as_str().unwrap(),
                x["pin"].as_str().unwrap()
            )
        })
        .collect();
    pins.sort();
    (net["name"].as_str().unwrap().to_string(), pins)
}

#[tokio::test(flavor = "multi_thread")]
async fn agent_draws_checks_and_exports_an_ldo_with_led() {
    let engine = SharedEngine::new(Engine::new().with_library(Arc::new(FixtureLib::new())));
    let cfg = McpConfig {
        enabled: true,
        port: 0,
        token: McpConfig::new_token(),
    };
    let handle = serve(engine.clone(), &cfg).await.expect("server starts");
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!(
            "http://127.0.0.1:{}/mcp",
            handle.port
        ))
        .auth_header(cfg.token.clone()),
    );
    let client = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("schematic-agent", "1"),
    )
    .serve(transport)
    .await
    .expect("client connects");
    let c = &client;

    ok(c, "project_new", json!({"name": "LDO and LED"})).await;
    let j1 = place(c, "Connector:Conn_01x02", [50.8, 76.2], None).await;
    let u1 = place(c, "Regulator_Linear:LDO_3V3", [114.3, 76.2], None).await;
    let c1 = place(c, "Device:C", [88.9, 96.52], Some("10u")).await;
    let c2 = place(c, "Device:C", [139.7, 96.52], Some("10u")).await;
    let r1 = place(c, "Device:R", [165.1, 76.2], Some("1k")).await;
    let d1 = place(c, "Device:LED", [190.5, 96.52], Some("red")).await;
    let p5 = power(c, "+5V", [76.2, 63.5]).await;
    let p33 = power(c, "+3V3", [139.7, 63.5]).await;
    let gnd = power(c, "GND", [114.3, 116.84]).await;
    let flag5 = power(c, "PWR_FLAG", [63.5, 63.5]).await;
    let flag_gnd = power(c, "PWR_FLAG", [101.6, 116.84]).await;

    // +5 V: connector pin 1, LDO input, input capacitor, supply symbol and flag.
    wire(c, (&j1, "1"), (&u1, "1")).await;
    wire(c, (&c1, "1"), (&u1, "1")).await;
    wire(c, (&p5, "1"), (&j1, "1")).await;
    wire(c, (&flag5, "1"), (&j1, "1")).await;
    // GND: connector pin 2, LDO ground, both capacitors, the LED cathode.
    wire(c, (&gnd, "1"), (&u1, "2")).await;
    wire(c, (&j1, "2"), (&gnd, "1")).await;
    wire(c, (&c1, "2"), (&gnd, "1")).await;
    wire(c, (&c2, "2"), (&gnd, "1")).await;
    wire(c, (&d1, "1"), (&gnd, "1")).await;
    wire(c, (&flag_gnd, "1"), (&gnd, "1")).await;
    // +3.3 V: LDO output, output capacitor, LED resistor.
    wire(c, (&u1, "3"), (&c2, "1")).await;
    wire(c, (&p33, "1"), (&u1, "3")).await;
    wire(c, (&u1, "3"), (&r1, "1")).await;
    // Resistor to the LED anode.
    wire(c, (&r1, "2"), (&d1, "2")).await;

    // Parts are numbered as they are placed: nothing is left to number.
    let numbered = ok(c, "sch_annotate", json!({})).await;
    assert_eq!(numbered["changed"], json!([]));

    let erc = ok(c, "run_erc", json!({})).await;
    assert_eq!(erc["errors"], 0, "ERC: {erc}");

    let netlist = ok(c, "sch_get_netlist", json!({})).await;
    let five = net_of(&netlist, "U1.1");
    assert_eq!(
        five,
        (
            "+5V".into(),
            vec!["C1.1".into(), "J1.1".into(), "U1.1".into()]
        )
    );
    let three = net_of(&netlist, "U1.3");
    assert_eq!(
        three,
        (
            "+3V3".into(),
            vec!["C2.1".into(), "R1.1".into(), "U1.3".into()]
        )
    );
    let ground = net_of(&netlist, "U1.2");
    assert_eq!(ground.0, "GND");
    assert_eq!(ground.1, ["C1.2", "C2.2", "D1.1", "J1.2", "U1.2"]);
    let led = net_of(&netlist, "D1.2");
    assert_eq!(led.1, ["D1.2", "R1.2"]);

    // A picture of the sheet, as an image block.
    let shot = call(
        c,
        "view_screenshot_2d",
        json!({"width": 800, "height": 500}),
    )
    .await;
    assert_eq!(shot.is_error, Some(false));
    let png = shot
        .content
        .iter()
        .find_map(|b| match b {
            ContentBlock::Image(i) => Some(i.data.clone()),
            _ => None,
        })
        .expect("an image block");
    let png = base64::engine::general_purpose::STANDARD
        .decode(png)
        .unwrap();
    assert!(png.starts_with(b"\x89PNG"));

    // A PDF that a PDF checker accepts.
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("ldo.pdf");
    ok(c, "export_pdf", json!({"path": pdf.to_string_lossy()})).await;
    assert!(pdf.metadata().unwrap().len() > 1000);
    match std::process::Command::new("qpdf")
        .arg("--check")
        .arg(&pdf)
        .output()
    {
        Ok(out) => assert!(
            out.status.success(),
            "qpdf --check: {}",
            String::from_utf8_lossy(&out.stdout)
        ),
        // CI installs qpdf; a machine without it still checks the rest.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("qpdf not installed: PDF structure not checked")
        }
        Err(e) => panic!("qpdf: {e}"),
    }

    client.cancel().await.unwrap();
    handle.shutdown().await;
}
