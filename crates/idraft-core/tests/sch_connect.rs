//! `sch_connect`: pin-to-pin wires routed around parts, labels when no
//! path exists.

mod common;

use common::run;
use common::schlib::sch_engine;
use idraft_core::ErrorCode;
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use idraft_core::model::{Document, Entity};
use idraft_core::schematic::units::{Pt, mm};
use serde_json::{Value, json};

fn p(x: f64, y: f64) -> Pt {
    Pt::new(mm(x), mm(y))
}

fn doc(e: &Engine) -> Document {
    e.document().unwrap().clone()
}

/// Places `Basic:R` with the given reference; returns its id.
fn r(e: &mut Engine, reference: &str, at: [f64; 2], sheet: Option<&Value>) -> Value {
    let mut params = json!({
        "lib_id": "Basic:R",
        "at": at,
        "properties": {"Reference": reference},
    });
    if let Some(s) = sheet {
        params["sheet"] = s.clone();
    }
    run(e, "sch_add_symbol", params)["id"].clone()
}

fn connect(e: &mut Engine, from: &str, to: &str) -> Value {
    run(e, "sch_connect", json!({"from": from, "to": to}))
}

fn wires(d: &Document) -> Vec<(Pt, Pt)> {
    let mut v: Vec<(Pt, Pt)> = d
        .entities
        .values()
        .filter_map(|e| match e {
            Entity::Wire(w) => Some(if w.a <= w.b { (w.a, w.b) } else { (w.b, w.a) }),
            _ => None,
        })
        .collect();
    v.sort();
    v
}

/// The net holding `reference.pin`, as `["R1.2", ...]` sorted.
fn net_of(e: &mut Engine, reference: &str, pin: &str) -> Vec<String> {
    let nl = run(e, "sch_get_netlist", json!({}));
    for n in nl["nets"].as_array().unwrap() {
        let pins: Vec<String> = n["pins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                format!(
                    "{}.{}",
                    p["reference"].as_str().unwrap(),
                    p["pin"].as_str().unwrap()
                )
            })
            .collect();
        if pins.iter().any(|x| *x == format!("{reference}.{pin}")) {
            let mut pins = pins;
            pins.sort();
            return pins;
        }
    }
    panic!("{reference}.{pin} is on no net");
}

fn labels(d: &Document) -> Vec<(String, Pt, String)> {
    let mut v: Vec<(String, Pt, String)> = d
        .entities
        .values()
        .filter_map(|e| match e {
            Entity::Label(l) => Some((
                l.text.clone(),
                l.at,
                serde_json::to_value(l.kind)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string(),
            )),
            _ => None,
        })
        .collect();
    v.sort();
    v
}

#[test]
fn straight_when_aligned() {
    let (mut e, _) = sch_engine();
    r(&mut e, "R1", [50.8, 50.8], None);
    r(&mut e, "R2", [50.8, 76.2], None);
    let out = connect(&mut e, "R1.2", "R2.1");
    assert_eq!(out["wire_ids"].as_array().unwrap().len(), 1);
    assert!(out["via_labels"].is_null());
    assert_eq!(wires(&doc(&e)), vec![(p(50.8, 54.61), p(50.8, 72.39))]);
    assert_eq!(net_of(&mut e, "R1", "2"), vec!["R1.2", "R2.1"]);
}

#[test]
fn l_shape_when_free() {
    let (mut e, _) = sch_engine();
    r(&mut e, "R1", [50.8, 50.8], None);
    r(&mut e, "R2", [76.2, 76.2], None);
    connect(&mut e, "R1.2", "R2.1");
    let w = wires(&doc(&e));
    assert_eq!(w.len(), 2, "{w:?}");
    // One corner, shared by both segments.
    let corners = [p(50.8, 72.39), p(76.2, 54.61)];
    assert!(
        corners
            .iter()
            .any(|c| w.iter().all(|(a, b)| a == c || b == c)),
        "{w:?}"
    );
    assert_eq!(net_of(&mut e, "R1", "2"), vec!["R1.2", "R2.1"]);
}

#[test]
fn goes_around_a_body() {
    let (mut e, _) = sch_engine();
    r(&mut e, "R1", [50.8, 50.8], None);
    // R2 lies across the straight line, its pins off it.
    run(
        &mut e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:R", "at": [50.8, 76.2], "rotation": 90,
               "properties": {"Reference": "R2"}}),
    );
    r(&mut e, "R3", [50.8, 101.6], None);
    let out = connect(&mut e, "R1.2", "R3.1");
    assert!(out["wire_ids"].as_array().unwrap().len() >= 3, "{out}");
    let d = doc(&e);
    // No segment touches R2's outline (x 46.99..54.61, y 75.18..77.22).
    for (a, b) in wires(&d) {
        let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
        let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
        let clear = x1 < mm(46.9) || x0 > mm(54.7) || y1 < mm(75.1) || y0 > mm(77.3);
        assert!(clear, "segment {a:?}-{b:?} crosses R2");
    }
    assert_eq!(net_of(&mut e, "R1", "2"), vec!["R1.2", "R3.1"]);
    assert_eq!(net_of(&mut e, "R2", "1"), vec!["R2.1"]);
}

#[test]
fn joins_existing_net_with_junction() {
    let (mut e, _) = sch_engine();
    r(&mut e, "R1", [50.8, 50.8], None);
    r(&mut e, "R2", [76.2, 50.8], None);
    run(
        &mut e,
        "sch_add_wire",
        json!({"points": [[50.8, 54.61], [50.8, 63.5]]}),
    );
    let out = connect(&mut e, "R2.2", "R1.2");
    let junctions: Vec<Pt> = doc(&e)
        .entities
        .values()
        .filter_map(|x| match x {
            Entity::Junction(j) => Some(j.at),
            _ => None,
        })
        .collect();
    assert_eq!(junctions, vec![p(50.8, 54.61)]);
    assert_eq!(out["junctions"].as_array().unwrap().len(), 1);
    assert_eq!(net_of(&mut e, "R1", "2"), vec!["R1.2", "R2.2"]);
}

#[test]
fn no_path_uses_labels() {
    let (mut e, _) = sch_engine();
    r(&mut e, "R1", [50.8, 50.8], None);
    r(&mut e, "R2", [76.2, 50.8], None);
    // Every way out of R1.2's end is taken.
    for at in [[49.53, 54.61], [52.07, 54.61], [50.8, 55.88]] {
        run(&mut e, "sch_add_no_connect", json!({ "at": at }));
    }
    let out = connect(&mut e, "R1.2", "R2.2");
    assert_eq!(out["via_labels"], "N$1");
    assert!(out["wire_ids"].as_array().unwrap().is_empty());
    let d = doc(&e);
    assert!(wires(&d).is_empty());
    assert_eq!(
        labels(&d),
        vec![
            ("N$1".into(), p(50.8, 54.61), "local".into()),
            ("N$1".into(), p(76.2, 54.61), "local".into()),
        ]
    );
    assert_eq!(net_of(&mut e, "R1", "2"), vec!["R1.2", "R2.2"]);

    // A pin already on a named net lends its name; it gets no second label.
    run(
        &mut e,
        "sch_add_net_label",
        json!({"kind": "local", "text": "VOUT", "at": [76.2, 46.99]}),
    );
    // The `from` pin's name wins.
    let out = connect(&mut e, "R2.1", "R1.2");
    assert_eq!(out["via_labels"], "VOUT");
    let vout: Vec<_> = labels(&doc(&e))
        .into_iter()
        .filter(|l| l.0 == "VOUT")
        .collect();
    assert_eq!(vout.len(), 2, "{vout:?}");
    assert_eq!(net_of(&mut e, "R2", "1"), vec!["R1.2", "R2.1", "R2.2"]);
}

#[test]
fn different_sheets_use_global_labels() {
    let (mut e, _) = sch_engine();
    r(&mut e, "R1", [50.8, 50.8], None);
    let child = run(&mut e, "sch_add_sheet", json!({"name": "Child"}))["sheet_id"].clone();
    r(&mut e, "R2", [50.8, 50.8], Some(&child));
    let out = connect(&mut e, "R1.1", "R2.1");
    assert_eq!(out["via_labels"], "N$1");
    let ls = labels(&doc(&e));
    assert_eq!(ls.len(), 2);
    assert!(ls.iter().all(|l| l.0 == "N$1" && l.2 == "global"), "{ls:?}");
    assert_eq!(net_of(&mut e, "R1", "1"), vec!["R1.1", "R2.1"]);
}

#[test]
fn pin_reference_errors() {
    let (mut e, _) = sch_engine();
    r(&mut e, "R1", [50.8, 50.8], None);
    r(&mut e, "R2", [76.2, 50.8], None);
    let err = |e: &mut Engine, from: Value, to: Value| {
        e.execute(
            "sch_connect",
            json!({"from": from, "to": to}),
            Origin::Human,
        )
        .unwrap_err()
    };
    let x = err(&mut e, json!("R9.1"), json!("R2.1"));
    assert_eq!(x.code, ErrorCode::NotFound);
    assert!(x.message.contains("R9"), "{}", x.message);
    let x = err(&mut e, json!("R1.9"), json!("R2.1"));
    assert_eq!(x.code, ErrorCode::NotFound);
    assert!(x.message.contains("1, 2"), "{}", x.message);
    let x = err(&mut e, json!("R1"), json!("R2.1"));
    assert_eq!(x.code, ErrorCode::InvalidParams);
    let x = err(&mut e, json!("R1.1"), json!("R1.1"));
    assert_eq!(x.code, ErrorCode::InvalidParams);

    // The object form names a part by id.
    let id = doc(&e)
        .entities
        .iter()
        .find_map(|(id, x)| match x {
            Entity::Symbol(s) if s.reference() == "R1" => Some(id.clone()),
            _ => None,
        })
        .unwrap();
    let out = run(
        &mut e,
        "sch_connect",
        json!({"from": {"id": id, "pin": "2"}, "to": "R2.2"}),
    );
    assert!(!out["wire_ids"].as_array().unwrap().is_empty());
}

#[test]
fn reaches_a_pin_wired_on_every_side() {
    let (mut e, _) = sch_engine();
    r(&mut e, "R1", [50.8, 50.8], None);
    r(&mut e, "R2", [76.2, 50.8], None);
    // R1.2 already has wires from the left, the right and below; its body
    // is above. The new wire ends on one of those wires instead.
    for to in [[45.72, 54.61], [55.88, 54.61], [50.8, 59.69]] {
        run(
            &mut e,
            "sch_add_wire",
            json!({"points": [[50.8, 54.61], to]}),
        );
    }
    let before = wires(&doc(&e)).len();
    let out = connect(&mut e, "R2.2", "R1.2");
    assert!(out["via_labels"].is_null(), "{out}");
    assert!(wires(&doc(&e)).len() > before);
    assert_eq!(net_of(&mut e, "R1", "2"), vec!["R1.2", "R2.2"]);
}

#[test]
fn already_connected_pins_need_nothing() {
    let (mut e, _) = sch_engine();
    r(&mut e, "R1", [50.8, 50.8], None);
    r(&mut e, "R2", [76.2, 50.8], None);
    connect(&mut e, "R1.2", "R2.2");
    let before = wires(&doc(&e));
    let out = connect(&mut e, "R2.2", "R1.2");
    assert_eq!(out["wire_ids"], json!([]));
    assert!(out["via_labels"].is_null());
    assert_eq!(wires(&doc(&e)), before);
}
