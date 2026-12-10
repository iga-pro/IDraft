//! Reference numbering: on placement and with `sch_annotate`.

mod common;

use common::run;
use common::schlib::sch_engine;
use idraft_core::engine::Engine;
use idraft_core::model::Entity;
use idraft_core::schematic::annotate::next_free;
use serde_json::{Value, json};

fn add(e: &mut Engine, lib_id: &str, at: [f64; 2], extra: Value) -> Value {
    let mut p = json!({ "lib_id": lib_id, "at": at });
    if let Value::Object(m) = extra {
        p.as_object_mut().unwrap().extend(m);
    }
    run(e, "sch_add_symbol", p)
}

fn set_ref(e: &mut Engine, id: &Value, r: &str) {
    run(
        e,
        "sch_set_property",
        json!({"id": id, "key": "Reference", "value": r}),
    );
}

fn ref_of(e: &Engine, id: &Value) -> String {
    let id = serde_json::from_value(id.clone()).unwrap();
    match e.document().unwrap().entities.get(&id) {
        Some(Entity::Symbol(s)) => s.reference().to_string(),
        other => panic!("not a part: {other:?}"),
    }
}

fn annotate(e: &mut Engine, p: Value) -> Value {
    run(e, "sch_annotate", p)
}

#[test]
fn placing_numbers_r1_r2() {
    let (mut e, _) = sch_engine();
    let a = add(&mut e, "Basic:R", [10.16, 10.16], json!({}));
    let b = add(&mut e, "Basic:R", [20.32, 10.16], json!({}));
    assert_eq!(a["reference"], "R1");
    assert_eq!(b["reference"], "R2");
    // A reference given in full is kept.
    let c = add(
        &mut e,
        "Basic:R",
        [30.48, 10.16],
        json!({"properties": {"Reference": "R7"}}),
    );
    assert_eq!(c["reference"], "R7");
    let d = add(&mut e, "Basic:R", [40.64, 10.16], json!({}));
    assert_eq!(d["reference"], "R8");
    assert_eq!(next_free(e.document().unwrap(), "R"), 9);
    assert_eq!(next_free(e.document().unwrap(), "C"), 1);
}

#[test]
fn gaps_are_reused_only_by_annotate_all() {
    let (mut e, _) = sch_engine();
    let r1 = add(&mut e, "Basic:R", [10.16, 10.16], json!({}))["id"].clone();
    let r2 = add(&mut e, "Basic:R", [20.32, 10.16], json!({}))["id"].clone();
    let r3 = add(&mut e, "Basic:R", [30.48, 10.16], json!({}))["id"].clone();
    run(&mut e, "sch_delete", json!({ "ids": [r2] }));
    let r4 = add(&mut e, "Basic:R", [40.64, 10.16], json!({}));
    assert_eq!(r4["reference"], "R4");
    let r4 = r4["id"].clone();

    set_ref(&mut e, &r4, "R?");
    let out = annotate(&mut e, json!({"scope": "unannotated"}));
    assert_eq!(
        out["changed"],
        json!([{"id": r4, "from": "R?", "to": "R4"}])
    );

    let out = annotate(&mut e, json!({"scope": "all"}));
    assert_eq!(
        out["changed"],
        json!([
            {"id": r3, "from": "R3", "to": "R2"},
            {"id": r4, "from": "R4", "to": "R3"},
        ])
    );
    assert_eq!(ref_of(&e, &r1), "R1");
}

/// Three parts: A at (50, 10), B at (10, 50), C at (10, 10).
fn three(e: &mut Engine) -> [Value; 3] {
    [[50.8, 10.16], [10.16, 50.8], [10.16, 10.16]].map(|at| {
        let id = add(e, "Basic:R", at, json!({}))["id"].clone();
        set_ref(e, &id, "R?");
        id
    })
}

#[test]
fn order_x_then_y() {
    let (mut e, _) = sch_engine();
    let [a, b, c] = three(&mut e);
    annotate(&mut e, json!({"scope": "all", "order": "x_then_y"}));
    assert_eq!(
        [ref_of(&e, &c), ref_of(&e, &b), ref_of(&e, &a)],
        ["R1", "R2", "R3"]
    );
}

#[test]
fn order_y_then_x() {
    let (mut e, _) = sch_engine();
    let [a, b, c] = three(&mut e);
    annotate(&mut e, json!({"scope": "all", "order": "y_then_x"}));
    assert_eq!(
        [ref_of(&e, &c), ref_of(&e, &a), ref_of(&e, &b)],
        ["R1", "R2", "R3"]
    );
}

#[test]
fn per_sheet_hundreds() {
    let (mut e, _) = sch_engine();
    let a = add(&mut e, "Basic:R", [10.16, 10.16], json!({}))["id"].clone();
    let b = add(&mut e, "Basic:R", [20.32, 10.16], json!({}))["id"].clone();
    let child = run(&mut e, "sch_add_sheet", json!({"name": "Child"}))["sheet_id"].clone();
    let c = add(&mut e, "Basic:R", [10.16, 10.16], json!({ "sheet": child }))["id"].clone();
    annotate(&mut e, json!({"scope": "all", "per_sheet_hundreds": true}));
    assert_eq!(
        [ref_of(&e, &a), ref_of(&e, &b), ref_of(&e, &c)],
        ["R101", "R102", "R201"]
    );
    // The choice is kept for parts placed later.
    let d = add(&mut e, "Basic:R", [20.32, 10.16], json!({ "sheet": child }));
    assert_eq!(d["reference"], "R202");
    let f = add(&mut e, "Basic:R", [30.48, 10.16], json!({}));
    assert_eq!(f["reference"], "R103");
}

#[test]
fn multi_unit_shares_number() {
    let (mut e, _) = sch_engine();
    let a = add(&mut e, "Basic:Op", [10.16, 10.16], json!({}));
    let b = add(&mut e, "Basic:Op", [40.64, 10.16], json!({"unit": 2}));
    let c = add(&mut e, "Basic:Op", [70.0, 10.16], json!({"unit": 2}));
    assert_eq!(a["reference"], "U1");
    assert_eq!(b["reference"], "U1");
    assert_eq!(c["reference"], "U2");

    // Annotating everything keeps the units of one part together.
    let ids = [a["id"].clone(), b["id"].clone(), c["id"].clone()];
    set_ref(&mut e, &ids[0], "U5");
    set_ref(&mut e, &ids[1], "U5");
    set_ref(&mut e, &ids[2], "U9");
    annotate(&mut e, json!({"scope": "all"}));
    assert_eq!(ids.clone().map(|i| ref_of(&e, &i)), ["U1", "U1", "U2"]);
}

#[test]
fn power_gets_hash_pwr() {
    let (mut e, _) = sch_engine();
    let a = run(
        &mut e,
        "sch_add_power",
        json!({"name": "GND", "at": [0, 0]}),
    );
    let b = run(
        &mut e,
        "sch_add_power",
        json!({"name": "GND", "at": [10.16, 0]}),
    );
    assert_eq!(a["reference"], "#PWR01");
    assert_eq!(b["reference"], "#PWR02");
}

#[test]
fn annotate_is_one_undo_step() {
    let (mut e, _) = sch_engine();
    let [a, b, c] = three(&mut e);
    annotate(&mut e, json!({"scope": "all"}));
    assert_eq!(ref_of(&e, &a), "R3");
    run(&mut e, "undo", json!({}));
    for id in [a, b, c] {
        assert_eq!(ref_of(&e, &id), "R?");
    }
}
