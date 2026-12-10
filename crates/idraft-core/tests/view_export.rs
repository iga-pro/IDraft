//! Screenshots, highlights and PDF/SVG export.

mod common;

use std::sync::{Arc, Mutex};

use base64::Engine as _;
use common::run;
use common::schlib::{SchLib, sch_engine};
use idraft_core::ErrorCode;
use idraft_core::engine::{Engine, Viewer};
use idraft_core::history::Origin;
use idraft_core::model::EntityId;
use serde_json::{Value, json};

fn drawing(e: &mut Engine) -> Value {
    let r = run(
        e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:R", "at": [50.8, 50.8]}),
    );
    run(
        e,
        "sch_add_wire",
        json!({"points": [[50.8, 46.99], [50.8, 38.1], [76.2, 38.1]]}),
    );
    r["id"].clone()
}

fn decode(shot: &Value) -> tiny_skia::Pixmap {
    assert_eq!(shot["image"]["mime"], "image/png");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(shot["image"]["data"].as_str().unwrap())
        .unwrap();
    tiny_skia::Pixmap::decode_png(&bytes).unwrap()
}

#[test]
fn screenshot_is_png_of_requested_size() {
    let (mut e, _) = sch_engine();
    drawing(&mut e);
    let shot = run(
        &mut e,
        "view_screenshot_2d",
        json!({"width": 800, "height": 500}),
    );
    let px = decode(&shot);
    assert_eq!((px.width(), px.height()), (800, 500));
    // The whole A4 page by default.
    assert_eq!(shot["area"], json!([[0.0, 0.0], [297.0, 210.0]]));
    // A zoomed area also works and defaults to 1600×1000.
    let shot = run(
        &mut e,
        "view_screenshot_2d",
        json!({"area": [[40, 30], [90, 60]]}),
    );
    let px = decode(&shot);
    assert_eq!((px.width(), px.height()), (1600, 1000));
}

#[test]
fn screenshot_size_limit() {
    let (mut e, _) = sch_engine();
    drawing(&mut e);
    run(
        &mut e,
        "view_screenshot_2d",
        json!({"width": 4096, "height": 16}),
    );
    for bad in [
        json!({"width": 4097}),
        json!({"height": 8}),
        json!({"width": 0}),
    ] {
        let err = e
            .execute("view_screenshot_2d", bad, Origin::Human)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidParams, "{}", err.message);
    }
}

#[test]
fn screenshot_dark_differs_from_light() {
    let (mut e, _) = sch_engine();
    drawing(&mut e);
    let size = json!({"width": 64, "height": 64});
    let mut light = size.clone();
    light["theme"] = json!("light");
    let mut dark = size;
    dark["theme"] = json!("dark");
    let a = decode(&run(&mut e, "view_screenshot_2d", light));
    let b = decode(&run(&mut e, "view_screenshot_2d", dark));
    assert_ne!(a.data(), b.data());
}

#[test]
fn export_pdf_one_page_per_sheet() {
    let (mut e, _) = sch_engine();
    drawing(&mut e);
    run(&mut e, "sch_add_sheet", json!({"name": "Power"}));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sch.pdf");
    let out = run(
        &mut e,
        "export_pdf",
        json!({"path": path.to_str().unwrap()}),
    );
    assert_eq!(out["pages"], 2);
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 2"));
    assert!(text.contains("(Power)"), "a bookmark per sheet");
    // Monochrome and a sheet subset.
    let sheets = run(&mut e, "sch_list_sheets", json!({}))["sheets"].clone();
    let root = sheets[0]["id"].clone();
    let out = run(
        &mut e,
        "export_pdf",
        json!({"path": path.to_str().unwrap(), "sheets": [root], "monochrome": true}),
    );
    assert_eq!(out["pages"], 1);
    // Writing into a missing folder is an `io` error.
    let err = e
        .execute(
            "export_pdf",
            json!({"path": dir.path().join("no/such/dir/x.pdf").to_str().unwrap()}),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Io);
}

#[test]
fn export_svg_writes_file() {
    let (mut e, _) = sch_engine();
    let id = drawing(&mut e);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("root.svg");
    run(
        &mut e,
        "export_svg",
        json!({"path": path.to_str().unwrap()}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("<svg "));
    assert!(text.contains("viewBox=\"0 0 297 210\""));
    assert!(text.contains(&format!("data-owner=\"{}\"", id.as_str().unwrap())));
}

#[test]
fn highlight_without_window_says_not_shown() {
    let (mut e, _) = sch_engine();
    let id = drawing(&mut e);
    let out = run(&mut e, "view_highlight", json!({ "ids": [id] }));
    assert_eq!(out["shown"], false);
    let err = e
        .execute(
            "view_highlight",
            json!({"ids": [id], "seconds": 31}),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
}

#[derive(Default)]
struct Window {
    seen: Mutex<Vec<(Vec<EntityId>, u32)>>,
}

impl Viewer for Window {
    fn highlight(&self, ids: &[EntityId], seconds: u32) -> bool {
        self.seen.lock().unwrap().push((ids.to_vec(), seconds));
        true
    }
}

#[test]
fn highlight_reaches_the_window() {
    let window = Arc::new(Window::default());
    let mut e = Engine::new()
        .with_library(SchLib::new())
        .with_viewer(window.clone());
    run(&mut e, "project_new", json!({"name": "V"}));
    let id = drawing(&mut e);
    let nets = run(&mut e, "sch_get_netlist", json!({}));
    let net = nets["nets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["pins"][0]["pin"] == "1")
        .unwrap()["name"]
        .clone();
    let out = run(&mut e, "view_highlight", json!({"net": net, "seconds": 3}));
    assert_eq!(out["shown"], true);
    let seen = window.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].1, 3);
    let id: EntityId = serde_json::from_value(id).unwrap();
    assert!(seen[0].0.contains(&id), "the part on the net");
    assert!(seen[0].0.len() >= 3, "the part and both wire segments");
}

#[test]
fn highlight_net_at_a_point() {
    let window = Arc::new(Window::default());
    let mut e = Engine::new()
        .with_library(SchLib::new())
        .with_viewer(window.clone());
    run(&mut e, "project_new", json!({"name": "V"}));
    let id = drawing(&mut e);
    let sheet = run(&mut e, "sch_list_sheets", json!({}))["sheets"][0]["id"].clone();
    // A point inside the wire's second segment.
    let out = run(
        &mut e,
        "view_highlight",
        json!({"at": {"sheet": sheet, "point": [63.5, 38.1]}}),
    );
    let id: EntityId = serde_json::from_value(id).unwrap();
    let ids: Vec<EntityId> = serde_json::from_value(out["ids"].clone()).unwrap();
    assert!(ids.contains(&id), "the part on the net");
    // Nothing there: no net, nothing shown.
    let err = e
        .execute(
            "view_highlight",
            json!({"at": {"sheet": sheet, "point": [10.0, 10.0]}}),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
}
