//! Wires, buses, junctions, labels, sheet pins and text.

mod common;

use common::run;
use common::schlib::sch_engine;
use idraft_core::ErrorCode;
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use idraft_core::model::{Document, Entity, EntityId};
use idraft_core::schematic::bus::{expand_bus, expand_bus_with, next_label};
use idraft_core::schematic::model::{LabelShape, SheetPin, SheetSymbol};
use idraft_core::schematic::units::{Pt, mm};
use serde_json::{Value, json};

fn doc(e: &Engine) -> Document {
    e.document().unwrap().clone()
}

fn try_run(e: &mut Engine, id: &str, p: Value) -> Result<Value, idraft_core::CoreError> {
    e.execute(id, p, Origin::Human).map(|o| o.result)
}

fn p(x: f64, y: f64) -> Pt {
    Pt::new(mm(x), mm(y))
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

fn junctions(d: &Document) -> Vec<Pt> {
    let mut v: Vec<Pt> = d
        .entities
        .values()
        .filter_map(|e| match e {
            Entity::Junction(j) => Some(j.at),
            _ => None,
        })
        .collect();
    v.sort();
    v
}

fn wire(e: &mut Engine, pts: Value) -> Value {
    run(e, "sch_add_wire", json!({ "points": pts }))
}

#[test]
fn diagonal_segment_rejected() {
    let (mut e, _) = sch_engine();
    let err = try_run(
        &mut e,
        "sch_add_wire",
        json!({"points": [[0, 0], [2.54, 2.54]]}),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
    let err = try_run(&mut e, "sch_add_wire", json!({"points": [[0, 0]]})).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
    // Zero-length steps are dropped, not refused.
    let r = wire(&mut e, json!([[0, 0], [0, 0], [2.54, 0]]));
    assert_eq!(r["ids"].as_array().unwrap().len(), 1);
    assert_eq!(wires(&doc(&e)), [(p(0.0, 0.0), p(2.54, 0.0))]);
}

#[test]
fn t_on_wire_adds_junction_and_splits() {
    let (mut e, _) = sch_engine();
    wire(&mut e, json!([[0, 0], [10.16, 0]]));
    let r = wire(&mut e, json!([[5.08, 0], [5.08, 5.08]]));
    assert_eq!(r["junctions"].as_array().unwrap().len(), 1);
    let d = doc(&e);
    assert_eq!(
        wires(&d),
        [
            (p(0.0, 0.0), p(5.08, 0.0)),
            (p(5.08, 0.0), p(5.08, 5.08)),
            (p(5.08, 0.0), p(10.16, 0.0)),
        ]
    );
    assert_eq!(junctions(&d), [p(5.08, 0.0)]);

    // The other way round: a new wire over an existing wire end.
    let (mut e, _) = sch_engine();
    wire(&mut e, json!([[5.08, 0], [5.08, 5.08]]));
    wire(&mut e, json!([[0, 0], [10.16, 0]]));
    let d = doc(&e);
    assert_eq!(wires(&d).len(), 3);
    assert_eq!(junctions(&d), [p(5.08, 0.0)]);
}

#[test]
fn crossing_wires_no_junction() {
    let (mut e, _) = sch_engine();
    wire(&mut e, json!([[0, 0], [10.16, 0]]));
    let r = wire(&mut e, json!([[5.08, -5.08], [5.08, 5.08]]));
    assert_eq!(r["junctions"], json!([]));
    let d = doc(&e);
    assert_eq!(wires(&d).len(), 2);
    assert!(junctions(&d).is_empty());
}

#[test]
fn three_ends_meet_junction() {
    let (mut e, _) = sch_engine();
    // Two ends meeting (a corner) need no junction.
    wire(&mut e, json!([[0, 0], [5.08, 0], [5.08, 5.08]]));
    assert!(junctions(&doc(&e)).is_empty());
    wire(&mut e, json!([[5.08, 0], [10.16, 0]]));
    assert_eq!(junctions(&doc(&e)), [p(5.08, 0.0)]);

    // A pin counts like a wire end.
    let (mut e, _) = sch_engine();
    run(
        &mut e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:R", "at": [50.8, 50.8]}),
    );
    wire(&mut e, json!([[50.8, 46.99], [45.72, 46.99]]));
    assert!(junctions(&doc(&e)).is_empty());
    wire(&mut e, json!([[50.8, 46.99], [55.88, 46.99]]));
    assert_eq!(junctions(&doc(&e)), [p(50.8, 46.99)]);
}

#[test]
fn expand_bus_forms() {
    let s = |v: &[&str]| Some(v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    assert_eq!(expand_bus("D[0..3]"), s(&["D0", "D1", "D2", "D3"]));
    assert_eq!(expand_bus("A[3..1]"), s(&["A3", "A2", "A1"]));
    assert_eq!(expand_bus("{SDA SCL}"), s(&["SDA", "SCL"]));
    assert_eq!(expand_bus("I2C{SDA SCL}"), s(&["I2C.SDA", "I2C.SCL"]));
    assert_eq!(expand_bus("{D[0..1] CLK}"), s(&["D0", "D1", "CLK"]));
    assert_eq!(expand_bus("VCC"), None);
    assert_eq!(expand_bus("D[0..x]"), None);
    assert_eq!(expand_bus("[0..3]"), None);
    assert_eq!(expand_bus("{}"), None);
}

#[test]
fn expand_bus_reads_kicad_group_syntax() {
    let s = |v: &[&str]| Some(v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    // KiCad accepts commas between members.
    assert_eq!(
        expand_bus("SPI{SCK, MOSI, MISO}"),
        s(&["SPI.SCK", "SPI.MOSI", "SPI.MISO"])
    );
    // ~{…}, ^{…} and _{…} are text formatting, not a group.
    assert_eq!(expand_bus("~{RESET}"), None);
    assert_eq!(expand_bus("V_{CC}"), None);
    assert_eq!(
        expand_bus("SWD{~{RESET}, SWDIO}"),
        s(&["SWD.~{RESET}", "SWD.SWDIO"])
    );
    assert_eq!(expand_bus("~{EN}{A B}"), s(&["~{EN}.A", "~{EN}.B"]));
    assert_eq!(expand_bus("A B{C}"), None);
}

#[test]
fn expand_bus_with_aliases() {
    let s = |v: &[&str]| Some(v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    let aliases = std::collections::BTreeMap::from([(
        "DATA".to_string(),
        vec!["D0".to_string(), "D[1..2]".to_string(), "CLK".to_string()],
    )]);
    let x = |n: &str| expand_bus_with(n, &aliases);
    assert_eq!(x("{DATA}"), s(&["D0", "D1", "D2", "CLK"]));
    assert_eq!(
        x("MEM{DATA}"),
        s(&["MEM.D0", "MEM.D1", "MEM.D2", "MEM.CLK"])
    );
    assert_eq!(x("{DATA RST}"), s(&["D0", "D1", "D2", "CLK", "RST"]));
    // A bare alias name is a bus too, as in KiCad.
    assert_eq!(x("DATA"), s(&["D0", "D1", "D2", "CLK"]));
    assert_eq!(x("OTHER"), None);
}

#[test]
fn next_label_increments() {
    assert_eq!(next_label("D0"), "D1");
    assert_eq!(next_label("A9"), "A10");
    assert_eq!(next_label("D09"), "D10");
    assert_eq!(next_label("R1_2"), "R1_3");
    assert_eq!(next_label("CLK"), "CLK");
    assert_eq!(next_label("D[0..7]"), "D[0..7]");
}

fn sheet_box(d: &Document, child: &Value) -> SheetSymbol {
    d.entities
        .values()
        .find_map(|e| match e {
            Entity::SheetSymbol(b) if b.child.0 == child.as_str().unwrap() => Some(b.clone()),
            _ => None,
        })
        .unwrap()
}

fn pin_names(pins: &[SheetPin]) -> Vec<&str> {
    pins.iter().map(|p| p.name.as_str()).collect()
}

#[test]
fn hier_label_adds_and_removes_sheet_pin() {
    let (mut e, _) = sch_engine();
    run(
        &mut e,
        "sch_add_wire",
        json!({"points": [[0, 0], [2.54, 0]]}),
    ); // creates root
    let s = run(&mut e, "sch_add_sheet", json!({"name": "Power"}));
    let child = s["sheet_id"].clone();
    let label = |e: &mut Engine, text: &str, y: f64, shape: &str| {
        run(
            e,
            "sch_add_net_label",
            json!({"kind": "hierarchical", "text": text, "sheet": child, "at": [25.4, y], "shape": shape}),
        )
    };
    let before = doc(&e);
    let vin1 = label(&mut e, "VIN", 25.4, "input");
    let b = sheet_box(&doc(&e), &child);
    assert_eq!(pin_names(&b.pins), ["VIN"]);
    assert_eq!(b.pins[0].shape, LabelShape::Input);
    assert_eq!(b.pins[0].at.x, b.at.x, "on the left edge");
    assert!(b.pins[0].at.y > b.at.y && b.pins[0].at.y < b.at.y + b.size.y);
    // Label and pin are one undo step.
    run(&mut e, "undo", json!({}));
    assert_eq!(doc(&e), before);
    run(&mut e, "redo", json!({}));

    let vin2 = label(&mut e, "VIN", 30.48, "input");
    assert_eq!(pin_names(&sheet_box(&doc(&e), &child).pins), ["VIN"]);
    let en = label(&mut e, "EN", 35.56, "input");
    let b = sheet_box(&doc(&e), &child);
    assert_eq!(pin_names(&b.pins), ["VIN", "EN"]);
    assert_ne!(b.pins[0].at, b.pins[1].at);
    let en_at = b.pins[1].at;

    // Renaming the only EN label renames its pin in place.
    run(
        &mut e,
        "sch_set_label",
        json!({"id": en["id"], "text": "ENABLE"}),
    );
    let b = sheet_box(&doc(&e), &child);
    assert_eq!(pin_names(&b.pins), ["VIN", "ENABLE"]);
    assert_eq!(b.pins[1].at, en_at);

    // The pin goes with the last label of its name.
    run(&mut e, "sch_delete", json!({"ids": [vin1["id"]]}));
    assert_eq!(
        pin_names(&sheet_box(&doc(&e), &child).pins),
        ["VIN", "ENABLE"]
    );
    run(&mut e, "sch_delete", json!({"ids": [vin2["id"]]}));
    assert_eq!(pin_names(&sheet_box(&doc(&e), &child).pins), ["ENABLE"]);
    run(&mut e, "undo", json!({}));
    assert_eq!(
        pin_names(&sheet_box(&doc(&e), &child).pins),
        ["VIN", "ENABLE"]
    );

    // On the root sheet a hierarchical label has no box to add a pin to.
    run(
        &mut e,
        "sch_add_net_label",
        json!({"kind": "hierarchical", "text": "X", "at": [0, 0]}),
    );
}

#[test]
fn label_text_is_checked() {
    let (mut e, _) = sch_engine();
    for text in ["", "  ", "A\nB"] {
        let err = try_run(
            &mut e,
            "sch_add_net_label",
            json!({"kind": "local", "text": text, "at": [0, 0]}),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidParams, "{text:?}");
    }
}

#[test]
fn bus_entry_directions() {
    let (mut e, _) = sch_engine();
    for (dir, size) in [
        ("up_right", [2.54, -2.54]),
        ("down_right", [2.54, 2.54]),
        ("up_left", [-2.54, -2.54]),
        ("down_left", [-2.54, 2.54]),
    ] {
        let r = run(
            &mut e,
            "sch_add_bus_entry",
            json!({"at": [10.16, 10.16], "direction": dir}),
        );
        let id = EntityId(r["id"].as_str().unwrap().into());
        let Entity::BusEntry(b) = &doc(&e).entities[&id] else {
            panic!()
        };
        assert_eq!(b.size, p(size[0], size[1]), "{dir}");
    }
}

#[test]
fn every_command_undo_redo() {
    let (mut e, _) = sch_engine();
    let l = run(
        &mut e,
        "sch_add_net_label",
        json!({"kind": "global", "text": "SDA", "at": [0, 0], "shape": "bidirectional"}),
    );
    let steps: Vec<(&str, Value)> = vec![
        (
            "sch_add_wire",
            json!({"points": [[0, 0], [10.16, 0], [10.16, 10.16]]}),
        ),
        (
            "sch_add_bus",
            json!({"points": [[0, 20.32], [20.32, 20.32]]}),
        ),
        (
            "sch_add_bus_entry",
            json!({"at": [5.08, 20.32], "direction": "down_right"}),
        ),
        ("sch_add_junction", json!({"at": [2.54, 0]})),
        ("sch_add_no_connect", json!({"at": [30.48, 30.48]})),
        (
            "sch_add_net_label",
            json!({"kind": "local", "text": "D0", "at": [10.16, 10.16], "rotation": 90}),
        ),
        (
            "sch_add_text",
            json!({"text": "Power section", "at": [50.8, 10.16]}),
        ),
        (
            "sch_set_label",
            json!({"id": l["id"], "text": "SCL", "shape": "output"}),
        ),
    ];
    for (cmd, params) in steps {
        let before = doc(&e);
        run(&mut e, cmd, params);
        let after = doc(&e);
        assert_ne!(before, after, "{cmd} changed nothing");
        run(&mut e, "undo", json!({}));
        assert_eq!(doc(&e), before, "undo of {cmd}");
        run(&mut e, "redo", json!({}));
        assert_eq!(doc(&e), after, "redo of {cmd}");
    }
}
