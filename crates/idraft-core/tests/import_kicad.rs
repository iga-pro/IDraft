//! `import_kicad_schematic`: KiCad `.kicad_sch` hierarchies become a project.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use common::run;
use idraft_core::ErrorCode;
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use idraft_core::model::{Document, Entity};
use serde_json::{Value, json};

fn sch(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../idraft-kicad/tests/fixtures/sch")
        .join(name)
}

fn import(e: &mut Engine, path: &Path) -> Value {
    run(
        e,
        "import_kicad_schematic",
        json!({"path": path.to_string_lossy()}),
    )
}

fn imported(name: &str) -> (Engine, Value) {
    let mut e = Engine::new();
    let r = import(&mut e, &sch(name));
    (e, r)
}

fn doc(e: &Engine) -> &Document {
    e.document().unwrap()
}

fn references(d: &Document) -> BTreeSet<String> {
    d.entities
        .values()
        .filter_map(|e| match e {
            Entity::Symbol(s) => Some(s.reference().to_string()),
            _ => None,
        })
        .collect()
}

fn count(d: &Document, kind: &str) -> usize {
    d.entities
        .values()
        .filter(|e| e.type_name() == kind)
        .count()
}

/// Nets as sets of `Ref.pin`, with every name the net carries.
fn nets(e: &mut Engine) -> Vec<(BTreeSet<String>, BTreeSet<String>)> {
    let n = run(e, "sch_get_netlist", json!({}));
    n["nets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|net| {
            let pins = net["pins"]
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
            let mut names: BTreeSet<String> = net["aliases"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap().to_string())
                .collect();
            names.insert(net["name"].as_str().unwrap().to_string());
            (pins, names)
        })
        .collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// The net holding exactly these pins; panics when there is none.
fn net_of(nets: &[(BTreeSet<String>, BTreeSet<String>)], pins: &[&str]) -> BTreeSet<String> {
    let want = set(pins);
    nets.iter()
        .find(|(p, _)| *p == want)
        .unwrap_or_else(|| panic!("no net with exactly {want:?}: {nets:?}"))
        .1
        .clone()
}

fn skipped(r: &Value) -> Vec<(String, String, u64)> {
    r["report"]["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["file"].as_str().unwrap().to_string(),
                s["kind"].as_str().unwrap().to_string(),
                s["count"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn hierarchy_imports() {
    let (e, r) = imported("root.kicad_sch");
    assert_eq!(r["project"]["name"], "root");
    assert_eq!(r["report"]["sheets"], 2);
    assert_eq!(r["report"]["symbols"], 6);
    assert_eq!(r["report"]["wires"], 7);
    let d = doc(&e);
    let sheets: Vec<_> = d
        .entities
        .iter()
        .filter_map(|(id, e)| match e {
            Entity::Sheet(s) => Some((id.clone(), s.clone())),
            _ => None,
        })
        .collect();
    let (root_id, root) = sheets.iter().find(|(_, s)| s.parent.is_none()).unwrap();
    let (_, sub) = sheets.iter().find(|(_, s)| s.parent.is_some()).unwrap();
    assert_eq!(root.page, 1);
    assert_eq!(root.title_block.title, "Fixture");
    assert_eq!(root.title_block.revision, "A");
    assert_eq!((sub.name.as_str(), sub.page), ("sub", 2));
    assert_eq!(sub.parent.as_ref(), Some(root_id));
    let box_ = d
        .entities
        .values()
        .find_map(|e| match e {
            Entity::SheetSymbol(s) => Some(s.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(&box_.sheet, root_id);
    assert_eq!(box_.pins.len(), 1);
    assert_eq!(box_.pins[0].name, "OUT");
    assert_eq!(count(d, "junction"), 1);
    assert_eq!(count(d, "no_connect"), 1);
    assert_eq!(count(d, "label"), 3);
    let text = d
        .entities
        .values()
        .find_map(|e| match e {
            Entity::Text(t) => Some(t.text.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(text, "hello\nworld");
    assert_eq!(count(d, "lib_symbol"), 2, "one copy per library symbol");
    // A fresh project: nothing to undo, nothing to save over.
    assert!(!e.state().project.unwrap().dirty);
}

#[test]
fn references_from_instances() {
    let (e, _) = imported("root.kicad_sch");
    let d = doc(&e);
    assert_eq!(
        references(d),
        set(&["#PWR01", "#PWR02", "R1", "R10", "R2", "R3"])
    );
    let r1 = d
        .entities
        .values()
        .find_map(|e| match e {
            Entity::Symbol(s) if s.reference() == "R1" => Some(s.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(r1.field("Value"), Some("10k"));
    assert_eq!(
        r1.field("Footprint"),
        Some("Resistor_SMD:R_0603_1608Metric")
    );
    assert_eq!(r1.field("Sim.Device"), None, "simulation is not imported");
    // KiCad 6 keeps references in the root's symbol_instances.
    let (e6, _) = imported("v6.kicad_sch");
    assert_eq!(references(doc(&e6)), set(&["R7"]));
}

#[test]
fn reused_sheet_becomes_copies_with_report() {
    let (e, r) = imported("reused.kicad_sch");
    let d = doc(&e);
    assert_eq!(r["report"]["sheets"], 3);
    assert_eq!(count(d, "sheet"), 3);
    assert_eq!(references(d), set(&["#PWR03", "#PWR04", "R20", "R30"]));
    assert_eq!(
        r["report"]["duplicated_sheets"],
        json!([{"file": "sub.kicad_sch", "copies": 2}])
    );
    let mut e = e;
    let n = nets(&mut e);
    assert!(net_of(&n, &["R20.2", "R30.2"]).contains("GND"));
    net_of(&n, &["R20.1"]);
    net_of(&n, &["R30.1"]);
}

/// Copies `files` (fixture name → name in `dir`) into `dir`.
fn copy_into(dir: &Path, files: &[(&str, &str)]) {
    for (from, to) in files {
        let to = dir.join(to);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(sch(from), to).unwrap();
    }
}

#[test]
fn missing_subsheet_reported() {
    let dir = tempfile::tempdir().unwrap();
    copy_into(dir.path(), &[("root.kicad_sch", "root.kicad_sch")]);
    let mut e = Engine::new();
    let r = import(&mut e, &dir.path().join("root.kicad_sch"));
    let s = skipped(&r);
    assert!(
        s.contains(&("sub.kicad_sch".into(), "sheet_file".into(), 1)),
        "{s:?}"
    );
    // The box stays, with an empty sheet behind it.
    assert_eq!(r["report"]["sheets"], 2);
    assert_eq!(count(doc(&e), "sheet_symbol"), 1);
    assert_eq!(references(doc(&e)), set(&["#PWR01", "R1", "R2", "R3"]));
}

#[test]
fn backslash_sheetfile() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::read_to_string(sch("root.kicad_sch"))
        .unwrap()
        .replace(
            "\"Sheetfile\" \"sub.kicad_sch\"",
            "\"Sheetfile\" \"parts\\\\sub.kicad_sch\"",
        );
    assert!(root.contains("parts\\\\sub"));
    std::fs::write(dir.path().join("root.kicad_sch"), root).unwrap();
    copy_into(dir.path(), &[("sub.kicad_sch", "parts/sub.kicad_sch")]);
    let mut e = Engine::new();
    let r = import(&mut e, &dir.path().join("root.kicad_sch"));
    assert!(references(doc(&e)).contains("R10"));
    assert!(skipped(&r).iter().all(|(_, k, _)| k != "sheet_file"), "{r}");
}

#[test]
fn non_ascii_path() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Схема проект 电路");
    copy_into(
        &folder,
        &[
            ("root.kicad_sch", "Плата.kicad_sch"),
            ("sub.kicad_sch", "sub.kicad_sch"),
        ],
    );
    let mut e = Engine::new();
    let r = import(&mut e, &folder.join("Плата.kicad_sch"));
    assert_eq!(r["project"]["name"], "Плата");
    assert!(references(doc(&e)).contains("R10"));
}

#[test]
fn skipped_items_reported() {
    let (_, r) = imported("skipped.kicad_sch");
    let s = skipped(&r);
    for (kind, n) in [
        ("image", 1),
        ("table", 1),
        ("text_box", 1),
        ("rule_area", 1),
        ("directive_label", 2),
        ("graphic", 1),
    ] {
        assert!(
            s.contains(&("skipped.kicad_sch".into(), kind.into(), n)),
            "{kind}: {s:?}"
        );
    }
    for item in r["report"]["skipped"].as_array().unwrap() {
        assert!(!item["note"].as_str().unwrap().is_empty(), "{item}");
    }
    let (_, r) = imported("root.kicad_sch");
    assert!(skipped(&r).contains(&("root.kicad_sch".into(), "simulation".into(), 1)));
}

#[test]
fn netlist_of_fixture_matches_expected() {
    // Written by hand from the fixture, by KiCad's connection rules.
    let (mut e, _) = imported("root.kicad_sch");
    let n = nets(&mut e);
    assert!(net_of(&n, &["R1.1", "R3.2"]).contains("VIN"));
    assert!(net_of(&n, &["R1.2", "R10.2"]).contains("GND"));
    net_of(&n, &["R10.1", "R2.2"]);
    // Local labels carry the sheet path, as in KiCad.
    assert!(net_of(&n, &["R2.1"]).contains("/N1"), "{n:?}");
    net_of(&n, &["R3.1"]);
    assert_eq!(n.iter().filter(|(p, _)| !p.is_empty()).count(), 5, "{n:?}");

    let (mut e, _) = imported("bus.kicad_sch");
    let n = nets(&mut e);
    assert!(net_of(&n, &["R5.1"]).contains("/D0"), "{n:?}");
    assert!(net_of(&n, &["R6.1"]).contains("/D1"), "{n:?}");

    // Mirrored part (KiCad 6 file): pin 2 is at the top, on label X.
    let (mut e, _) = imported("v6.kicad_sch");
    let n = nets(&mut e);
    assert!(net_of(&n, &["R7.2"]).contains("/X"), "{n:?}");
}

#[test]
fn paper_and_warnings() {
    let (e, _) = imported("v6.kicad_sch");
    let root = doc(&e)
        .entities
        .values()
        .find_map(|e| match e {
            Entity::Sheet(s) => Some(s.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(root.frame, idraft_core::schematic::model::Frame::A3);
    let (_, r) = imported("future.kicad_sch");
    let w = r["report"]["warnings"].to_string();
    assert!(w.contains("future.kicad_sch") && w.contains("newer"), "{w}");
    assert!(w.contains("frobnicate"), "{w}");
}

#[test]
fn bad_files_are_errors() {
    let mut e = Engine::new();
    let err = e
        .execute(
            "import_kicad_schematic",
            json!({"path": "/nonexistent/x.kicad_sch"}),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Io);
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.kicad_sch");
    std::fs::write(&bad, "(kicad_sch (version 20250114) (wire (pts (xy 0 0))))").unwrap();
    let err = e
        .execute(
            "import_kicad_schematic",
            json!({"path": bad.to_string_lossy()}),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidFile);
    assert!(err.message.contains("bad.kicad_sch"), "{}", err.message);
    assert!(e.document().is_none(), "nothing opened on failure");
}

#[test]
fn agent_cannot_discard_unsaved_work() {
    let mut e = common::engine_with_project("Board");
    run(&mut e, "project_set_name", json!({"name": "Edited"}));
    let err = e
        .execute(
            "import_kicad_schematic",
            json!({"path": sch("root.kicad_sch").to_string_lossy()}),
            Origin::Agent {
                session: "claude-code".into(),
            },
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::UnsavedChanges);
    assert_eq!(e.state().project.unwrap().name, "Edited");
}

#[test]
fn bus_alias_carries_members_through_a_sheet_pin() {
    let (mut e, r) = imported("alias.kicad_sch");
    assert!(skipped(&r).iter().all(|(_, k, _)| k != "bus_alias"), "{r}");
    let n = nets(&mut e);
    net_of(&n, &["R1.1", "R10.1"]);
    net_of(&n, &["R11.1", "R2.1"]);
}

#[test]
fn rotated_mirrored_symbol_turns_before_it_flips() {
    // KiCad turns a symbol first, then mirrors it: at 90° with `(mirror x)`
    // pin 1 of `Fix:R` (3.81 mm above the centre) lands 3.81 mm to the left.
    let text = std::fs::read_to_string(sch("v6.kicad_sch"))
        .unwrap()
        .replace("(at 40 50 0) (mirror x)", "(at 40 50 90) (mirror x)")
        .replace("(xy 40 46.19) (xy 40 40)", "(xy 36.19 50) (xy 40 40)");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("turned.kicad_sch");
    std::fs::write(&path, text).unwrap();
    let mut e = Engine::new();
    import(&mut e, &path);
    let n = nets(&mut e);
    assert_eq!(net_of(&n, &["R7.1"]), set(&["/X"]));
}

/// The `Value` field of the only part in a changed copy of `v6.kicad_sch`.
fn value_field(edit: impl Fn(String) -> String) -> idraft_core::schematic::model::Field {
    let text = edit(std::fs::read_to_string(sch("v6.kicad_sch")).unwrap());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f.kicad_sch");
    std::fs::write(&path, text).unwrap();
    let mut e = Engine::new();
    import(&mut e, &path);
    doc(&e)
        .entities
        .values()
        .find_map(|x| match x {
            idraft_core::model::Entity::Symbol(s) => {
                s.fields.iter().find(|f| f.key == "Value").cloned()
            }
            _ => None,
        })
        .unwrap()
}

#[test]
fn field_size_and_justify_are_kept() {
    use idraft_core::schematic::model::HJustify;
    let small = |t: String| {
        t.replace(
            r#"(property "Value" "1k" (id 1) (at 42 52 0) (effects (font (size 1.27 1.27))))"#,
            r#"(property "Value" "1k" (id 1) (at 42 52 0) (effects (font (size 0.5 0.5)) (justify left)))"#,
        )
    };
    let f = value_field(small);
    assert_eq!((f.size, f.justify), (500_000, HJustify::Left));
    // Mirrored left to right, the text grows the other way from its anchor.
    let f = value_field(|t| small(t).replace("(at 40 50 0) (mirror x)", "(at 40 50 0) (mirror y)"));
    assert_eq!(f.justify, HJustify::Right);
    // Untouched fields keep KiCad's 1.27 mm, centred.
    let f = value_field(|t| t);
    assert_eq!((f.size, f.justify), (1_270_000, HJustify::Center));
}
