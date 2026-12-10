//! Placing parts, power and sheets; moving, rotating, mirroring, deleting.

mod common;

use common::run;
use common::schlib::sch_engine;
use idraft_core::ErrorCode;
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use idraft_core::model::{Document, Entity, EntityId};
use idraft_core::schematic::geom::pin_points;
use idraft_core::schematic::model::{LibSymbol, SymbolInstance};
use idraft_core::schematic::units::{Mirror, Pt, Rot, mm};
use serde_json::{Value, json};

fn doc(e: &Engine) -> Document {
    e.document().unwrap().clone()
}

fn try_run(e: &mut Engine, id: &str, p: Value) -> Result<Value, idraft_core::CoreError> {
    e.execute(id, p, Origin::Human).map(|o| o.result)
}

fn add(e: &mut Engine, lib_id: &str, at: [f64; 2], extra: Value) -> Value {
    let mut p = json!({ "lib_id": lib_id, "at": at });
    if let Value::Object(m) = extra {
        p.as_object_mut().unwrap().extend(m);
    }
    run(e, "sch_add_symbol", p)
}

fn id(v: &Value) -> EntityId {
    EntityId(v["id"].as_str().unwrap().to_string())
}

fn count(d: &Document, f: impl Fn(&Entity) -> bool) -> usize {
    d.entities.values().filter(|e| f(e)).count()
}

fn instance(d: &Document, id: &EntityId) -> (SymbolInstance, LibSymbol) {
    let Entity::Symbol(s) = &d.entities[id] else {
        panic!("not a symbol")
    };
    let Entity::LibSymbol(l) = &d.entities[&s.lib] else {
        panic!("no lib symbol")
    };
    (s.clone(), l.clone())
}

/// Pins of a placed symbol relative to its origin.
fn pin_offsets(d: &Document, id: &EntityId) -> Vec<(String, Pt)> {
    let (s, l) = instance(d, id);
    pin_points(&s, &l)
        .into_iter()
        .map(|(n, p)| (n, p - s.transform.at))
        .collect()
}

fn p(x: f64, y: f64) -> Pt {
    Pt::new(mm(x), mm(y))
}

fn wires(d: &Document) -> Vec<(Pt, Pt)> {
    d.entities
        .values()
        .filter_map(|e| match e {
            Entity::Wire(w) => Some((w.a, w.b)),
            _ => None,
        })
        .collect()
}

/// True when the wires join `from` and `to` through shared ends.
fn joined(ws: &[(Pt, Pt)], from: Pt, to: Pt) -> bool {
    let mut seen = vec![from];
    let mut grew = true;
    while grew {
        grew = false;
        for (a, b) in ws {
            for (x, y) in [(a, b), (b, a)] {
                if seen.contains(x) && !seen.contains(y) {
                    seen.push(*y);
                    grew = true;
                }
            }
        }
    }
    seen.contains(&to)
}

#[test]
fn add_symbol_copies_lib_symbol_once() {
    let (mut e, _) = sch_engine();
    add(&mut e, "Basic:R", [50.8, 50.8], json!({}));
    add(&mut e, "Basic:R", [63.5, 50.8], json!({}));
    let d = doc(&e);
    assert_eq!(count(&d, |e| matches!(e, Entity::LibSymbol(_))), 1);
    assert_eq!(count(&d, |e| matches!(e, Entity::Symbol(_))), 2);
    assert_eq!(count(&d, |e| matches!(e, Entity::SchematicSettings(_))), 1);
    let sheets: Vec<_> = d
        .entities
        .values()
        .filter_map(|e| match e {
            Entity::Sheet(s) => Some(s.name.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(sheets, ["Root"]);
}

#[test]
fn add_symbol_result_has_pin_positions() {
    let (mut e, _) = sch_engine();
    let r = add(&mut e, "Basic:R", [50.8, 50.8], json!({}));
    assert_eq!(r["reference"], "R1");
    assert_eq!(
        r["pins"],
        json!([
            {"number": "1", "name": "", "electrical": "passive", "at": [50.8, 46.99]},
            {"number": "2", "name": "", "electrical": "passive", "at": [50.8, 54.61]}
        ])
    );
    // Library fields are copied, `ki_*` stay in the library copy.
    let (s, _) = instance(&doc(&e), &id(&r));
    let keys: Vec<_> = s.fields.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "Reference",
            "Value",
            "Footprint",
            "Datasheet",
            "Description"
        ]
    );
    assert!(!s.fields[2].visible, "Footprint is hidden in the library");
    // Given properties win.
    let r = add(
        &mut e,
        "Basic:R",
        [76.2, 50.8],
        json!({"properties": {"Value": "10k", "Footprint": "Resistor_SMD:R_0603_1608Metric", "MPN": "RC0603"}}),
    );
    let (s, _) = instance(&doc(&e), &id(&r));
    assert_eq!(s.field("Value"), Some("10k"));
    assert_eq!(s.field("Footprint"), Some("Resistor_SMD:R_0603_1608Metric"));
    assert_eq!(s.field("MPN"), Some("RC0603"));
}

#[test]
fn unit_two_has_other_pins() {
    let (mut e, _) = sch_engine();
    let numbers = |v: &Value| -> Vec<String> {
        v["pins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["number"].as_str().unwrap().to_string())
            .collect()
    };
    let u1 = add(&mut e, "Basic:Op", [50.8, 50.8], json!({}));
    let u2 = add(&mut e, "Basic:Op", [76.2, 50.8], json!({"unit": 2}));
    let u3 = add(&mut e, "Basic:Op", [101.6, 50.8], json!({"unit": 3}));
    assert_eq!(numbers(&u1), ["3", "1"]);
    assert_eq!(numbers(&u2), ["5"]);
    assert_eq!(numbers(&u3), ["8"]);
    let err = try_run(
        &mut e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:Op", "at": [0, 0], "unit": 4}),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
    let err = try_run(
        &mut e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:R", "at": [0, 0], "body_style": 2}),
    )
    .unwrap_err();
    assert_eq!(
        err.code,
        ErrorCode::InvalidParams,
        "R has no De Morgan style"
    );
}

#[test]
fn move_drags_attached_wire_ends() {
    let (mut e, _) = sch_engine();
    let r = add(&mut e, "Basic:R", [50.8, 50.8], json!({}));
    // A vertical wire from pin 1 up, then a horizontal one to the left.
    run(
        &mut e,
        "sch_add_wire",
        json!({"points": [[50.8, 46.99], [50.8, 38.1], [38.1, 38.1]]}),
    );
    run(
        &mut e,
        "sch_move",
        json!({"ids": [r["id"]], "delta": [2.54, 0]}),
    );
    let ws = wires(&doc(&e));
    for (a, b) in &ws {
        assert!(a.x == b.x || a.y == b.y, "diagonal wire {a:?}-{b:?}");
    }
    assert!(joined(&ws, p(38.1, 38.1), p(53.34, 46.99)), "{ws:?}");

    // Along the wire: the end just slides.
    run(
        &mut e,
        "sch_move",
        json!({"ids": [r["id"]], "delta": [0, 2.54]}),
    );
    let ws = wires(&doc(&e));
    assert!(joined(&ws, p(38.1, 38.1), p(53.34, 49.53)), "{ws:?}");
    for (a, b) in &ws {
        assert!(a.x == b.x || a.y == b.y, "diagonal wire {a:?}-{b:?}");
    }
}

#[test]
fn move_detach_leaves_wires() {
    let (mut e, _) = sch_engine();
    let r = add(&mut e, "Basic:R", [50.8, 50.8], json!({}));
    run(
        &mut e,
        "sch_add_wire",
        json!({"points": [[50.8, 46.99], [50.8, 38.1]]}),
    );
    let before = wires(&doc(&e));
    run(
        &mut e,
        "sch_move",
        json!({"ids": [r["id"]], "delta": [5.08, 0], "detach": true}),
    );
    assert_eq!(wires(&doc(&e)), before);
    let (s, _) = instance(&doc(&e), &id(&r));
    assert_eq!(s.transform.at, p(55.88, 50.8));
}

/// After turning by `rot` / flipping by `mirror`, each pin keeps its place
/// relative to the part, turned or flipped the same way.
fn check_turned(before: &[(String, Pt)], after: &[(String, Pt)], f: impl Fn(Pt) -> Pt) {
    assert_eq!(before.len(), after.len());
    for ((n0, p0), (n1, p1)) in before.iter().zip(after) {
        assert_eq!(n0, n1);
        assert_eq!(f(*p0), *p1, "pin {n0}");
    }
}

#[test]
fn rotate_moves_pins() {
    let (mut e, _) = sch_engine();
    for (unit, style) in [(1, 1), (3, 1), (2, 2)] {
        let s = add(
            &mut e,
            "Basic:Op",
            [101.6, 101.6],
            json!({"unit": unit, "body_style": style}),
        );
        let wire = run(
            &mut e,
            "sch_add_wire",
            json!({"points": [[0, 0], [10.16, 0]]}),
        );
        let wire_before = wires(&doc(&e));
        let before = pin_offsets(&doc(&e), &id(&s));
        run(&mut e, "sch_rotate", json!({"ids": [s["id"]], "angle": 90}));
        check_turned(&before, &pin_offsets(&doc(&e), &id(&s)), |v| {
            Rot::R90.turn(v)
        });
        let (inst, _) = instance(&doc(&e), &id(&s));
        assert_eq!(inst.transform.rot, Rot::R90);
        // Wires are not dragged by a rotation.
        assert_eq!(wires(&doc(&e)), wire_before);
        let _ = wire;
    }
}

#[test]
fn mirror_moves_pins() {
    let (mut e, _) = sch_engine();
    for unit in [1, 3] {
        let s = add(
            &mut e,
            "Basic:Op",
            [101.6, 101.6],
            json!({"unit": unit, "rotation": 90}),
        );
        let before = pin_offsets(&doc(&e), &id(&s));
        run(&mut e, "sch_mirror", json!({"ids": [s["id"]], "axis": "x"}));
        check_turned(&before, &pin_offsets(&doc(&e), &id(&s)), |v| {
            Mirror::X.flip(v)
        });
        let mid = pin_offsets(&doc(&e), &id(&s));
        run(&mut e, "sch_mirror", json!({"ids": [s["id"]], "axis": "y"}));
        check_turned(&mid, &pin_offsets(&doc(&e), &id(&s)), |v| Mirror::Y.flip(v));
    }
}

#[test]
fn delete_symbol_with_wires_undoes_in_one_step() {
    let (mut e, _) = sch_engine();
    let r = add(&mut e, "Basic:R", [50.8, 50.8], json!({}));
    run(
        &mut e,
        "sch_add_wire",
        json!({"points": [[50.8, 46.99], [50.8, 38.1]]}),
    );
    let before = doc(&e);
    run(&mut e, "sch_delete", json!({"ids": [r["id"]]}));
    let d = doc(&e);
    assert_eq!(count(&d, |e| matches!(e, Entity::Symbol(_))), 0);
    assert_eq!(
        count(&d, |e| matches!(e, Entity::LibSymbol(_))),
        0,
        "unused copy dropped"
    );
    assert_eq!(wires(&d).len(), 1);
    run(&mut e, "undo", json!({}));
    assert_eq!(doc(&e), before);
}

#[test]
fn delete_sheet_with_children_undoes_in_one_step() {
    let (mut e, _) = sch_engine();
    add(&mut e, "Basic:R", [50.8, 50.8], json!({}));
    let a = run(&mut e, "sch_add_sheet", json!({"name": "Power"}));
    let a_id = a["sheet_id"].clone();
    add(&mut e, "Basic:R", [25.4, 25.4], json!({"sheet": a_id}));
    let b = run(
        &mut e,
        "sch_add_sheet",
        json!({"name": "LDO", "parent": a_id}),
    );
    run(
        &mut e,
        "sch_add_wire",
        json!({"sheet": b["sheet_id"], "points": [[0, 0], [10.16, 0]]}),
    );
    let before = doc(&e);
    run(&mut e, "sch_delete_sheet", json!({"sheet": a_id}));
    let d = doc(&e);
    assert_eq!(count(&d, |e| matches!(e, Entity::Sheet(_))), 1);
    assert_eq!(count(&d, |e| matches!(e, Entity::SheetSymbol(_))), 0);
    assert_eq!(count(&d, |e| matches!(e, Entity::Symbol(_))), 1);
    assert_eq!(wires(&d).len(), 0);
    run(&mut e, "undo", json!({}));
    assert_eq!(doc(&e), before);

    let root = d
        .entities
        .iter()
        .find(|(_, e)| matches!(e, Entity::Sheet(_)))
        .unwrap()
        .0
        .clone();
    let err = try_run(&mut e, "sch_delete_sheet", json!({"sheet": root.0})).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
}

#[test]
fn power_unknown_name_suggests() {
    let (mut e, _) = sch_engine();
    let err = try_run(
        &mut e,
        "sch_add_power",
        json!({"name": "GNDX", "at": [0, 0]}),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
    assert!(err.message.contains("power:GND"), "{}", err.message);
    let g = run(
        &mut e,
        "sch_add_power",
        json!({"name": "GND", "at": [0, 0]}),
    );
    assert_eq!(g["reference"], "#PWR01");
}

#[test]
fn update_symbols_reports_and_applies() {
    let (mut e, lib) = sch_engine();
    let r = add(
        &mut e,
        "Basic:R",
        [50.8, 50.8],
        json!({"properties": {"Value": "1k"}}),
    );
    let mut changed = lib.get("Basic:R").unwrap();
    let mut pin = changed
        .units
        .iter()
        .flat_map(|u| u.pins.clone())
        .next()
        .unwrap();
    pin.number = "3".into();
    changed.units.last_mut().unwrap().pins.push(pin);
    lib.overrides
        .lock()
        .unwrap()
        .push(("Basic:R".into(), changed.clone()));

    let before = doc(&e);
    let report = run(&mut e, "sch_update_symbols", json!({"apply": false}));
    assert_eq!(report["symbols"][0]["lib_id"], "Basic:R");
    assert_eq!(report["symbols"][0]["changed"], true);
    assert_eq!(report["symbols"][0]["pins_added"], json!(["3"]));
    assert_eq!(doc(&e), before);

    run(&mut e, "sch_update_symbols", json!({"apply": true}));
    let (s, l) = instance(&doc(&e), &id(&r));
    assert_eq!(l.symbol, changed);
    assert_eq!(s.field("Value"), Some("1k"));
}

#[test]
fn every_command_undo_redo() {
    let (mut e, _) = sch_engine();
    let r = add(&mut e, "Basic:R", [50.8, 50.8], json!({}));
    let rid = r["id"].clone();
    let sheet = run(&mut e, "sch_add_sheet", json!({"name": "Sub"}));
    let sid = sheet["sheet_id"].clone();
    let steps: Vec<(&str, Value)> = vec![
        (
            "sch_add_symbol",
            json!({"lib_id": "Basic:Op", "at": [76.2, 50.8]}),
        ),
        ("sch_add_power", json!({"name": "GND", "at": [50.8, 63.5]})),
        (
            "sch_set_property",
            json!({"id": rid, "key": "Value", "value": "4k7"}),
        ),
        ("sch_move", json!({"ids": [rid], "delta": [2.54, 2.54]})),
        ("sch_rotate", json!({"ids": [rid], "angle": 270})),
        ("sch_mirror", json!({"ids": [rid], "axis": "y"})),
        ("sch_rename_sheet", json!({"sheet": sid, "name": "Power"})),
        (
            "sch_set_sheet",
            json!({"sheet": sid, "frame": "A3", "title_block": {"title": "PSU"}}),
        ),
        ("sch_add_sheet", json!({"name": "More"})),
        ("sch_delete", json!({"ids": [rid]})),
        ("sch_delete_sheet", json!({"sheet": sid})),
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

#[test]
fn field_justification_follows_its_growth() {
    use idraft_core::schematic::geom::{growth, justify_growing};
    use idraft_core::schematic::model::HJustify;
    let x = Pt::new(1000, 0);
    assert_eq!(justify_growing(Some(x), Rot::R0), HJustify::Left);
    assert_eq!(
        justify_growing(Some(Pt::new(-1000, 0)), Rot::R0),
        HJustify::Right
    );
    // Vertical text reads upwards: growing up is left-justified.
    assert_eq!(
        justify_growing(Some(Pt::new(0, -1000)), Rot::R90),
        HJustify::Left
    );
    assert_eq!(justify_growing(None, Rot::R0), HJustify::Center);
    assert_eq!(growth(HJustify::Left, Rot::R0), Some(x));
    assert_eq!(growth(HJustify::Right, Rot::R0), Some(Pt::new(-1000, 0)));
    assert_eq!(growth(HJustify::Center, Rot::R90), None);
    // Turned half way round, a left-justified field grows leftwards.
    let turned = growth(HJustify::Left, Rot::R0).map(|d| Rot::R180.turn(d));
    assert_eq!(justify_growing(turned, Rot::R0), HJustify::Right);
}
