//! Electrical rules check: one broken schematic per rule, a clean one,
//! levels, the pin matrix, exclusions and stable ids.

mod common;

use common::run;
use common::schbuild::{B, p};
use common::schlib::sch_engine;
use idraft_core::engine::Engine;
use idraft_core::schematic::connectivity::Connectivity;
use idraft_core::schematic::erc::{ErcSettings, check};
use idraft_core::schematic::model::LabelKind;
use serde_json::{Value, json};

fn part(e: &mut Engine, lib_id: &str, at: [f64; 2], props: Value) -> Value {
    run(
        e,
        "sch_add_symbol",
        json!({"lib_id": lib_id, "at": at, "properties": props}),
    )["id"]
        .clone()
}

fn power(e: &mut Engine, name: &str, at: [f64; 2]) {
    run(e, "sch_add_power", json!({"name": name, "at": at}));
}

fn wire(e: &mut Engine, pts: Value) {
    run(e, "sch_add_wire", json!({ "points": pts }));
}

const FP: &str = "Resistor_SMD:R_0603_1608Metric";

/// +3V3 — R1 — R2 — GND, with power flags on both rails (`flags`).
/// Returns R1's id.
fn base(e: &mut Engine, flags: bool) -> Value {
    let r1 = part(e, "Basic:R", [50.8, 50.8], json!({ "Footprint": FP }));
    part(e, "Basic:R", [50.8, 63.5], json!({ "Footprint": FP }));
    wire(e, json!([[50.8, 54.61], [50.8, 59.69]]));
    power(e, "+3V3", [50.8, 46.99]);
    power(e, "GND", [50.8, 67.31]);
    if flags {
        power(e, "PWR_FLAG", [50.8, 46.99]);
        power(e, "PWR_FLAG", [50.8, 67.31]);
    }
    r1
}

fn erc(e: &mut Engine) -> Value {
    run(e, "run_erc", json!({}))
}

fn rules(report: &Value) -> Vec<String> {
    report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["rule"].as_str().unwrap().to_string())
        .collect()
}

fn of_rule<'a>(report: &'a Value, rule: &str) -> Vec<&'a Value> {
    report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["rule"] == rule)
        .collect()
}

/// A lone resistor off to the side.
fn lone_r(e: &mut Engine) -> Value {
    part(e, "Basic:R", [101.6, 50.8], json!({ "Footprint": FP }))
}

type Breaker = fn(&mut Engine, &Value);

#[test]
fn each_broken_fixture_finds_its_rule() {
    let cases: Vec<(&str, Breaker)> = vec![
        ("pin_not_connected", |e, _| {
            lone_r(e);
        }),
        ("no_connect_connected", |e, _| {
            run(e, "sch_add_no_connect", json!({"at": [50.8, 54.61]}));
        }),
        ("pin_conflict", |e, _| {
            part(e, "Erc:Drv", [101.6, 50.8], json!({}));
            part(e, "Erc:Drv", [101.6, 76.2], json!({}));
            run(e, "sch_connect", json!({"from": "U1.2", "to": "U2.2"}));
        }),
        ("power_pin_not_driven", |e, _| {
            // VIN fed only through a resistor: nothing supplies it.
            part(e, "Erc:Reg", [101.6, 50.8], json!({}));
            power(e, "GND", [101.6, 55.88]);
            part(e, "Basic:R", [76.2, 50.8], json!({ "Footprint": FP }));
            run(e, "sch_connect", json!({"from": "R3.2", "to": "U1.1"}));
        }),
        ("single_pin_net", |e, _| {
            lone_r(e);
            wire(e, json!([[101.6, 46.99], [101.6, 40.64]]));
        }),
        ("duplicate_reference", |e, _| {
            part(
                e,
                "Basic:R",
                [101.6, 50.8],
                json!({"Reference": "R1", "Footprint": FP}),
            );
        }),
        ("unannotated", |e, _| {
            // Placing numbers a part; clearing the number by hand leaves `R?`.
            let id = lone_r(e);
            run(
                e,
                "sch_set_property",
                json!({"id": id, "key": "Reference", "value": "R?"}),
            );
        }),
        ("label_not_connected", |e, _| {
            run(
                e,
                "sch_add_net_label",
                json!({"kind": "local", "text": "FLOAT", "at": [101.6, 101.6]}),
            );
        }),
        ("global_label_shape", |e, _| {
            for (at, shape) in [([50.8, 54.61], "input"), ([50.8, 59.69], "output")] {
                run(
                    e,
                    "sch_add_net_label",
                    json!({"kind": "global", "text": "SIG", "at": at, "shape": shape}),
                );
            }
        }),
        ("hier_label_mismatch", |e, _| {
            run(
                e,
                "sch_add_net_label",
                json!({"kind": "hierarchical", "text": "H", "at": [50.8, 54.61]}),
            );
        }),
        ("wire_dangling", |e, _| {
            wire(e, json!([[50.8, 54.61], [63.5, 54.61]]));
        }),
        ("missing_footprint", |e, r1| {
            run(
                e,
                "sch_set_property",
                json!({"id": r1, "key": "Footprint", "value": ""}),
            );
        }),
    ];
    assert_eq!(cases.len(), 12);
    for (rule, breaker) in cases {
        let (mut e, _) = sch_engine();
        let r1 = base(&mut e, true);
        breaker(&mut e, &r1);
        let report = erc(&mut e);
        let found = of_rule(&report, rule);
        assert!(
            !found.is_empty(),
            "{rule} not found in {:?}",
            rules(&report)
        );
        let v = found[0];
        assert!(!v["message"].as_str().unwrap().is_empty());
        assert!(!v["objects"].as_array().unwrap().is_empty(), "{rule}: {v}");
        let x = run(&mut e, "explain_violation", json!({"id": v["id"]}));
        for k in ["what", "why", "how_to_fix"] {
            assert!(!x[k].as_str().unwrap().is_empty(), "{rule}: {x}");
        }
        assert_eq!(run(&mut e, "get_violations", json!({})), report);
    }
}

#[test]
fn clean_fixture_has_zero() {
    let (mut e, _) = sch_engine();
    base(&mut e, true);
    let report = erc(&mut e);
    assert_eq!(report["errors"], 0, "{:?}", rules(&report));
    assert_eq!(report["warnings"], 0, "{:?}", rules(&report));
    assert!(report["violations"].as_array().unwrap().is_empty());
}

#[test]
fn pwr_flag_drives_power_net() {
    let (mut e, _) = sch_engine();
    base(&mut e, false);
    let report = erc(&mut e);
    assert_eq!(
        of_rule(&report, "power_pin_not_driven").len(),
        2,
        "{report}"
    );
    power(&mut e, "PWR_FLAG", [50.8, 46.99]);
    let report = erc(&mut e);
    assert_eq!(
        of_rule(&report, "power_pin_not_driven").len(),
        1,
        "{report}"
    );
}

#[test]
fn multi_unit_duplicate_rule() {
    let (mut e, _) = sch_engine();
    let a = run(
        &mut e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:Op", "at": [50.8, 50.8]}),
    );
    let b = run(
        &mut e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:Op", "at": [101.6, 50.8], "unit": 2}),
    );
    assert_eq!(a["reference"], b["reference"]);
    assert!(of_rule(&erc(&mut e), "duplicate_reference").is_empty());
    run(
        &mut e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:Op", "at": [152.4, 50.8], "properties": {"Reference": "U1"}}),
    );
    let report = erc(&mut e);
    let d = of_rule(&report, "duplicate_reference");
    assert_eq!(d.len(), 1, "{report}");
    assert_eq!(d[0]["objects"].as_array().unwrap().len(), 2);
}

#[test]
fn levels_change_and_off_hides() {
    let (mut e, _) = sch_engine();
    let r1 = base(&mut e, true);
    run(
        &mut e,
        "sch_set_property",
        json!({"id": r1, "key": "Footprint", "value": ""}),
    );
    let report = erc(&mut e);
    assert_eq!(
        (report["errors"].clone(), report["warnings"].clone()),
        (json!(0), json!(1))
    );
    run(
        &mut e,
        "erc_set_rules",
        json!({"levels": {"missing_footprint": "error"}}),
    );
    let report = erc(&mut e);
    assert_eq!(
        (report["errors"].clone(), report["warnings"].clone()),
        (json!(1), json!(0))
    );
    assert_eq!(of_rule(&report, "missing_footprint")[0]["level"], "error");
    run(
        &mut e,
        "erc_set_rules",
        json!({"levels": {"missing_footprint": "off"}}),
    );
    let report = erc(&mut e);
    assert!(
        report["violations"].as_array().unwrap().is_empty(),
        "{report}"
    );
}

#[test]
fn matrix_edit_changes_result() {
    let (mut e, _) = sch_engine();
    base(&mut e, true);
    part(&mut e, "Erc:Drv", [101.6, 50.8], json!({}));
    part(&mut e, "Erc:Drv", [101.6, 76.2], json!({}));
    run(&mut e, "sch_connect", json!({"from": "U1.2", "to": "U2.2"}));
    let conflicts = of_rule(&erc(&mut e), "pin_conflict").len();
    assert_eq!(conflicts, 1);
    run(
        &mut e,
        "erc_set_rules",
        json!({"matrix": [{"a": "output", "b": "output", "level": "off"}]}),
    );
    assert!(of_rule(&erc(&mut e), "pin_conflict").is_empty());
}

#[test]
fn exclusion_hides_and_survives_save() {
    let (mut e, _) = sch_engine();
    let r1 = base(&mut e, true);
    run(
        &mut e,
        "sch_set_property",
        json!({"id": r1, "key": "Footprint", "value": ""}),
    );
    let report = erc(&mut e);
    let id = of_rule(&report, "missing_footprint")[0]["id"].clone();
    run(
        &mut e,
        "erc_exclude",
        json!({"id": id, "comment": "chosen later"}),
    );
    let check = |report: &Value| {
        let v = of_rule(report, "missing_footprint");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0]["excluded"], true);
        assert_eq!(report["warnings"], 0);
    };
    check(&erc(&mut e));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.idraft");
    run(
        &mut e,
        "project_save",
        json!({"path": path.to_str().unwrap()}),
    );
    let (mut e2, _) = sch_engine();
    run(
        &mut e2,
        "project_save",
        json!({"path": dir.path().join("y.idraft").to_str().unwrap()}),
    );
    run(
        &mut e2,
        "project_open",
        json!({"path": path.to_str().unwrap()}),
    );
    check(&erc(&mut e2));

    run(&mut e2, "erc_unexclude", json!({ "id": id }));
    assert_eq!(erc(&mut e2)["warnings"], 1);
}

#[test]
fn violation_ids_stable_between_runs() {
    let (mut e, _) = sch_engine();
    base(&mut e, true);
    lone_r(&mut e);
    let ids = |r: &Value| -> Vec<String> {
        let mut v: Vec<String> = r["violations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].as_str().unwrap().to_string())
            .collect();
        v.sort();
        v
    };
    let first = ids(&erc(&mut e));
    assert_eq!(first.len(), 2, "both pins of R3");
    assert_eq!(first, ids(&erc(&mut e)));
    // An unrelated edit keeps the ids.
    run(
        &mut e,
        "sch_add_text",
        json!({"text": "note", "at": [10.16, 10.16]}),
    );
    assert_eq!(first, ids(&erc(&mut e)));
}

#[test]
#[cfg_attr(debug_assertions, ignore)]
fn erc_budget_2000_symbols() {
    let mut b = B::new();
    for i in 0..2000 {
        let (x, y) = (12.7 * (i % 50) as f64, 20.32 * (i / 50) as f64);
        b.r(&format!("R{i}"), p(x, y));
        b.wire(&[p(x, y + 3.81), p(x, y + 6.35), p(x + 12.7, y + 6.35)]);
    }
    let t = std::time::Instant::now();
    let c = Connectivity::build(&b.doc);
    let v = check(&b.doc, &c, &ErcSettings::default());
    let took = t.elapsed();
    eprintln!("erc: {took:?}, {} violations", v.len());
    assert!(!v.is_empty());
    assert!(took.as_millis() <= 1000, "ERC took {took:?}");
}

#[test]
fn sheet_pin_without_label() {
    let mut b = B::new();
    b.child("Child", &[("EN", p(100.0, 22.54))]);
    let v = check(
        &b.doc,
        &Connectivity::build(&b.doc),
        &ErcSettings::default(),
    );
    let found: Vec<_> = v
        .iter()
        .filter(|x| x.rule == idraft_core::schematic::erc::RuleId::HierLabelMismatch)
        .collect();
    assert_eq!(found.len(), 1, "{v:?}");
    assert_eq!(found[0].params["label"], "EN");
}

#[test]
fn escaped_slash_matches_a_bare_one() {
    // `A/B` on the box and `A{slash}B` inside are one connection (KiCad).
    let mut b = B::new();
    let child = b.child("Child", &[("A/B", p(100.0, 22.54))]);
    b.label_on(&child, LabelKind::Hierarchical, "A{slash}B", p(50.8, 46.99));
    let v = check(
        &b.doc,
        &Connectivity::build(&b.doc),
        &ErcSettings::default(),
    );
    assert!(
        !v.iter()
            .any(|x| x.rule == idraft_core::schematic::erc::RuleId::HierLabelMismatch),
        "{v:?}"
    );
}
