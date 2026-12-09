//! Connectivity rules (spec §8), one small hand-built schematic per rule.

mod common;

use common::schlib::{SchLib, sch_engine};
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use idraft_core::model::{Document, Entity, EntityId};
use idraft_core::schematic::connectivity::{Connectivity, Net, netlist};
use idraft_core::schematic::model::{
    Field, Frame, Junction, Label, LabelKind, LabelShape, LibSymbol, SchematicSettings, Sheet,
    SheetPin, SheetSymbol, SymbolInstance, TitleBlock, Wire,
};
use idraft_core::schematic::units::{Pt, Rot, Transform, mm};
use serde_json::{Value, json};

fn p(x: f64, y: f64) -> Pt {
    Pt::new(mm(x), mm(y))
}

/// Builds a schematic entity by entity, without the editor's helpers (no
/// automatic junctions or wire splitting).
struct B {
    doc: Document,
    lib: std::sync::Arc<SchLib>,
    root: EntityId,
}

impl B {
    fn new() -> B {
        let mut doc = Document::new("T");
        let root = EntityId::new();
        doc.entities
            .insert(root.clone(), Entity::Sheet(sheet("Root", None, 1)));
        doc.entities.insert(
            EntityId::new(),
            Entity::SchematicSettings(SchematicSettings::default()),
        );
        B {
            doc,
            lib: SchLib::new(),
            root,
        }
    }

    fn put(&mut self, e: Entity) -> EntityId {
        let id = EntityId::new();
        self.doc.entities.insert(id.clone(), e);
        id
    }

    fn lib_copy(&mut self, lib_id: &str) -> EntityId {
        let found = self.doc.entities.iter().find_map(|(id, e)| match e {
            Entity::LibSymbol(l) if l.lib_id == lib_id => Some(id.clone()),
            _ => None,
        });
        found.unwrap_or_else(|| {
            let symbol = self.lib.get(lib_id).unwrap();
            self.put(Entity::LibSymbol(LibSymbol {
                lib_id: lib_id.into(),
                library: lib_id.split_once(':').unwrap().0.into(),
                symbol,
            }))
        })
    }

    /// A part: pin 1 of `Basic:R` is 3.81 mm above `at`, pin 2 below.
    fn sym(
        &mut self,
        sheet: &EntityId,
        lib_id: &str,
        reference: &str,
        value: &str,
        at: Pt,
    ) -> EntityId {
        let lib = self.lib_copy(lib_id);
        let field = |key: &str, value: &str| Field {
            key: key.into(),
            value: value.into(),
            at,
            rot: Rot::R0,
            visible: true,
        };
        self.put(Entity::Symbol(SymbolInstance {
            sheet: sheet.clone(),
            lib,
            unit: 1,
            body_style: 1,
            transform: Transform {
                at,
                ..Default::default()
            },
            fields: vec![field("Reference", reference), field("Value", value)],
            in_bom: true,
            on_board: true,
        }))
    }

    fn r(&mut self, reference: &str, at: Pt) -> EntityId {
        let root = self.root.clone();
        self.sym(&root, "Basic:R", reference, "10k", at)
    }

    fn wire_on(&mut self, sheet: &EntityId, pts: &[Pt]) {
        for w in pts.windows(2) {
            self.put(Entity::Wire(Wire {
                sheet: sheet.clone(),
                a: w[0],
                b: w[1],
            }));
        }
    }

    fn wire(&mut self, pts: &[Pt]) {
        let root = self.root.clone();
        self.wire_on(&root, pts);
    }

    fn bus_on(&mut self, sheet: &EntityId, a: Pt, b: Pt) {
        self.put(Entity::Bus(Wire {
            sheet: sheet.clone(),
            a,
            b,
        }));
    }

    fn junction(&mut self, at: Pt) {
        let sheet = self.root.clone();
        self.put(Entity::Junction(Junction { sheet, at }));
    }

    fn label_on(&mut self, sheet: &EntityId, kind: LabelKind, text: &str, at: Pt) -> EntityId {
        self.put(Entity::Label(Label {
            sheet: sheet.clone(),
            kind,
            text: text.into(),
            at,
            rot: Rot::R0,
            shape: LabelShape::Bidirectional,
        }))
    }

    fn label(&mut self, kind: LabelKind, text: &str, at: Pt) -> EntityId {
        let root = self.root.clone();
        self.label_on(&root, kind, text, at)
    }

    /// A child sheet of the root with its box at (100, 20), 25.4 × 20.32 mm.
    fn child(&mut self, name: &str, pins: &[(&str, Pt)]) -> EntityId {
        let id = self.put(Entity::Sheet(sheet(name, Some(self.root.clone()), 2)));
        self.put(Entity::SheetSymbol(SheetSymbol {
            sheet: self.root.clone(),
            child: id.clone(),
            at: p(100.0, 20.0),
            size: p(25.4, 20.32),
            pins: pins
                .iter()
                .map(|(n, at)| SheetPin {
                    name: n.to_string(),
                    shape: LabelShape::Input,
                    at: *at,
                })
                .collect(),
        }));
        id
    }

    fn nets(&self) -> Vec<Net> {
        netlist(&self.doc).nets
    }
}

fn sheet(name: &str, parent: Option<EntityId>, page: u32) -> Sheet {
    Sheet {
        name: name.into(),
        frame: Frame::A4,
        title_block: TitleBlock::default(),
        page,
        parent,
    }
}

/// `R1.1` style names of a net's pins.
fn pins(n: &Net) -> Vec<String> {
    n.pins
        .iter()
        .map(|p| format!("{}.{}", p.reference, p.pin))
        .collect()
}

fn net_with<'a>(nets: &'a [Net], pin: &str) -> &'a Net {
    nets.iter()
        .find(|n| pins(n).iter().any(|x| x == pin))
        .unwrap_or_else(|| panic!("no net has {pin}: {nets:#?}"))
}

fn same_net(nets: &[Net], a: &str, b: &str) -> bool {
    pins(net_with(nets, a)).iter().any(|x| x == b)
}

#[test]
fn endpoints_connect() {
    let mut b = B::new();
    b.r("R1", p(50.8, 50.8));
    b.r("R2", p(63.5, 50.8));
    b.wire(&[
        p(50.8, 46.99),
        p(50.8, 40.64),
        p(63.5, 40.64),
        p(63.5, 46.99),
    ]);
    let nets = b.nets();
    assert_eq!(pins(net_with(&nets, "R1.1")), ["R1.1", "R2.1"]);
    assert!(!same_net(&nets, "R1.1", "R1.2"));
}

#[test]
fn interior_needs_junction() {
    let mut b = B::new();
    b.r("R1", p(50.8, 50.8));
    b.r("R2", p(63.5, 50.8));
    // R2.1 at the right end of a horizontal wire; R1.1's stub ends on its middle.
    b.wire(&[p(40.64, 40.64), p(63.5, 40.64), p(63.5, 46.99)]);
    b.wire(&[p(50.8, 46.99), p(50.8, 40.64)]);
    assert!(!same_net(&b.nets(), "R1.1", "R2.1"));
    b.junction(p(50.8, 40.64));
    assert!(same_net(&b.nets(), "R1.1", "R2.1"));
}

#[test]
fn pin_on_wire_end() {
    let mut b = B::new();
    b.r("R1", p(50.8, 50.8));
    b.r("R2", p(63.5, 50.8));
    // A wire passing over R2.1 (not ending there) does not connect it.
    b.wire(&[p(50.8, 46.99), p(76.2, 46.99)]);
    let nets = b.nets();
    assert!(!same_net(&nets, "R1.1", "R2.1"));
    assert_eq!(net_with(&nets, "R1.1").name, "unconnected-(R1-Pad1)");
    b.wire(&[
        p(50.8, 46.99),
        p(50.8, 40.64),
        p(63.5, 40.64),
        p(63.5, 46.99),
    ]);
    assert!(same_net(&b.nets(), "R1.1", "R2.1"));
}

#[test]
fn pins_touching() {
    let mut b = B::new();
    b.r("R1", p(50.8, 50.8));
    b.r("R2", p(50.8, 58.42)); // R2.1 sits on R1.2
    assert!(same_net(&b.nets(), "R1.2", "R2.1"));
}

#[test]
fn label_mid_wire() {
    let mut b = B::new();
    b.r("R1", p(50.8, 50.8));
    b.r("R2", p(63.5, 50.8));
    b.wire(&[p(50.8, 46.99), p(50.8, 30.48)]);
    b.wire(&[p(63.5, 46.99), p(63.5, 30.48)]);
    b.label(LabelKind::Local, "SIG", p(50.8, 38.1));
    b.label(LabelKind::Local, "SIG", p(63.5, 35.56));
    let nets = b.nets();
    let n = net_with(&nets, "R1.1");
    assert_eq!(n.name, "/SIG");
    assert_eq!(pins(n), ["R1.1", "R2.1"]);
    assert_eq!(n.labels.len(), 2);
}

#[test]
fn local_labels_per_sheet_only() {
    let mut b = B::new();
    b.r("R1", p(50.8, 50.8));
    b.label(LabelKind::Local, "SIG", p(50.8, 46.99));
    let child = b.child("Child", &[]);
    b.sym(&child, "Basic:R", "R2", "1k", p(50.8, 50.8));
    b.label_on(&child, LabelKind::Local, "SIG", p(50.8, 46.99));
    let nets = b.nets();
    assert_eq!(net_with(&nets, "R1.1").name, "/SIG");
    assert_eq!(net_with(&nets, "R2.1").name, "/Child/SIG");
    assert!(!same_net(&nets, "R1.1", "R2.1"));
}

#[test]
fn global_and_power_join_sheets() {
    let mut b = B::new();
    b.r("R1", p(50.8, 50.8));
    b.label(LabelKind::Global, "VBUS", p(50.8, 46.99));
    let root = b.root.clone();
    b.sym(&root, "power:GND", "#PWR01", "GND", p(50.8, 54.61));
    let child = b.child("Child", &[]);
    b.sym(&child, "Basic:R", "R2", "1k", p(50.8, 50.8));
    b.label_on(&child, LabelKind::Global, "VBUS", p(50.8, 46.99));
    b.sym(&child, "power:GND", "#PWR02", "GND", p(50.8, 54.61));
    let nets = b.nets();
    let vbus = net_with(&nets, "R1.1");
    assert_eq!(vbus.name, "VBUS");
    assert_eq!(pins(vbus), ["R1.1", "R2.1"]);
    assert_eq!(vbus.sheets.len(), 2);
    let gnd = net_with(&nets, "R1.2");
    assert_eq!(gnd.name, "GND");
    // Power symbols are not parts: their pins are left out.
    assert_eq!(pins(gnd), ["R1.2", "R2.2"]);
    let parts: Vec<_> = netlist(&b.doc)
        .parts
        .into_iter()
        .map(|p| p.reference)
        .collect();
    assert_eq!(parts, ["R1", "R2"]);
}

#[test]
fn hierarchical_label_to_sheet_pin() {
    let mut b = B::new();
    let pin_at = p(100.0, 22.54);
    let child = b.child("Power", &[("VIN", pin_at)]);
    b.r("R1", p(50.8, 50.8));
    b.wire(&[p(50.8, 46.99), p(50.8, 22.54), pin_at]);
    b.label(LabelKind::Local, "PWR", p(50.8, 30.48));
    b.sym(&child, "Basic:R", "R2", "1k", p(50.8, 50.8));
    b.label_on(&child, LabelKind::Hierarchical, "VIN", p(50.8, 46.99));
    // Without a matching pin name nothing joins.
    b.label_on(&child, LabelKind::Hierarchical, "OTHER", p(50.8, 54.61));
    let nets = b.nets();
    let n = net_with(&nets, "R1.1");
    assert_eq!(pins(n), ["R1.1", "R2.1"]);
    assert_eq!(n.name, "/Power/VIN");
    assert_eq!(n.aliases, ["/PWR"]);
    assert!(!same_net(&nets, "R1.1", "R2.2"));
}

#[test]
fn bus_members_via_labels() {
    let mut b = B::new();
    let root = b.root.clone();
    let pin_at = p(100.0, 22.54);
    let child = b.child("Bus", &[("D[0..1]", pin_at)]);
    // Root: a bus named DATA[0..1] from the sheet pin; wires labelled DATA0/1.
    b.bus_on(&root, pin_at, p(80.0, 22.54));
    b.label(LabelKind::Local, "DATA[0..1]", p(90.0, 22.54));
    b.r("R1", p(50.8, 50.8));
    b.r("R2", p(63.5, 50.8));
    b.label(LabelKind::Local, "DATA0", p(50.8, 46.99));
    b.label(LabelKind::Local, "DATA1", p(63.5, 46.99));
    // Child: a bus with the hierarchical label D[0..1]; R3 on D0, R4 on D1.
    b.bus_on(&child, p(10.16, 10.16), p(30.48, 10.16));
    b.label_on(&child, LabelKind::Hierarchical, "D[0..1]", p(10.16, 10.16));
    b.sym(&child, "Basic:R", "R3", "1k", p(50.8, 50.8));
    b.sym(&child, "Basic:R", "R4", "1k", p(63.5, 50.8));
    b.label_on(&child, LabelKind::Local, "D0", p(50.8, 46.99));
    b.label_on(&child, LabelKind::Local, "D1", p(63.5, 46.99));
    let nets = b.nets();
    assert!(same_net(&nets, "R1.1", "R3.1"), "{nets:#?}");
    assert!(same_net(&nets, "R2.1", "R4.1"));
    assert!(!same_net(&nets, "R1.1", "R4.1"));
    let n = net_with(&nets, "R1.1");
    assert_eq!(n.name, "/DATA0");
    assert_eq!(n.aliases, ["/Bus/D0"]);
}

#[test]
fn unnamed_net_name_like_kicad() {
    let mut b = B::new();
    b.r("R10", p(50.8, 50.8));
    b.r("R2", p(63.5, 50.8));
    b.wire(&[
        p(50.8, 46.99),
        p(50.8, 40.64),
        p(63.5, 40.64),
        p(63.5, 46.99),
    ]);
    let nets = b.nets();
    assert_eq!(net_with(&nets, "R10.1").name, "Net-(R2-Pad1)");
    assert_eq!(net_with(&nets, "R10.2").name, "unconnected-(R10-Pad2)");
}

#[test]
fn name_priority_and_aliases() {
    let mut b = B::new();
    b.r("R1", p(50.8, 50.8));
    b.wire(&[p(50.8, 46.99), p(50.8, 30.48)]);
    b.label(LabelKind::Local, "L", p(50.8, 33.02));
    b.label(LabelKind::Global, "G", p(50.8, 35.56));
    let root = b.root.clone();
    b.sym(&root, "power:GND", "#PWR01", "GND", p(50.8, 30.48));
    let nets = b.nets();
    let n = net_with(&nets, "R1.1");
    assert_eq!(n.name, "GND");
    assert_eq!(n.aliases, ["G", "/L"]);
}

#[test]
fn natural_sort_of_references() {
    let mut b = B::new();
    for (i, r) in ["R10", "R2", "R1"].iter().enumerate() {
        b.r(r, p(50.8 + 12.7 * i as f64, 50.8));
        b.label(LabelKind::Local, "BUS", p(50.8 + 12.7 * i as f64, 46.99));
    }
    let nl = netlist(&b.doc);
    let n = net_with(&nl.nets, "R1.1");
    assert_eq!(pins(n), ["R1.1", "R2.1", "R10.1"]);
    let parts: Vec<_> = nl.parts.iter().map(|p| p.reference.as_str()).collect();
    assert_eq!(parts, ["R1", "R2", "R10"]);
    let names: Vec<_> = nl.nets.iter().map(|n| n.name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_by(|a, b| idraft_core::schematic::connectivity::natural_cmp(a, b));
    assert_eq!(names, sorted);
}

/// A small deterministic random source.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

fn ids_of(d: &Document, f: impl Fn(&Entity) -> bool) -> Vec<EntityId> {
    d.entities
        .iter()
        .filter(|(_, e)| f(e))
        .map(|(id, _)| id.clone())
        .collect()
}

#[test]
fn incremental_update_matches_full() {
    let (mut e, _) = sch_engine();
    let mut conn = Connectivity::default();
    let mut rng = Lcg(7);
    let grid = |rng: &mut Lcg| 2.54 * (10 + rng.next(20)) as f64;
    let exec = |e: &mut Engine, conn: &mut Connectivity, cmd: &str, params: Value| {
        if let Ok(out) = e.execute(cmd, params, Origin::Human) {
            conn.update(e.document().unwrap(), &out.changed);
        }
    };
    for step in 0..300 {
        let d = e.document().unwrap().clone();
        let symbols = ids_of(&d, |e| matches!(e, Entity::Symbol(_)));
        let sheets = ids_of(&d, |e| matches!(e, Entity::Sheet(_)));
        let on_sheet = ids_of(&d, |e| e.sheet().is_some());
        let sheet = if sheets.is_empty() {
            Value::Null
        } else {
            json!(sheets[rng.next(sheets.len())])
        };
        let (x, y) = (grid(&mut rng), grid(&mut rng));
        let (x2, y2) = (grid(&mut rng), grid(&mut rng));
        let (cmd, params) = match rng.next(10) {
            0 | 1 => (
                "sch_add_symbol",
                json!({"lib_id": "Basic:R", "at": [x, y], "sheet": sheet,
                       "properties": {"Reference": format!("R{step}")}}),
            ),
            2 | 3 => (
                "sch_add_wire",
                json!({"sheet": sheet, "points": [[x, y], [x2, y], [x2, y2]]}),
            ),
            4 => {
                let kind = ["local", "global", "hierarchical"][rng.next(3)];
                let text = ["A", "B", "VIN"][rng.next(3)];
                (
                    "sch_add_net_label",
                    json!({"sheet": sheet, "kind": kind, "text": text, "at": [x, y]}),
                )
            }
            5 if !symbols.is_empty() => (
                "sch_move",
                json!({"ids": [symbols[rng.next(symbols.len())]], "delta": [2.54, 0]}),
            ),
            6 if !on_sheet.is_empty() => (
                "sch_delete",
                json!({"ids": [on_sheet[rng.next(on_sheet.len())]]}),
            ),
            7 => ("undo", json!({})),
            8 if rng.next(4) == 0 => ("sch_add_sheet", json!({"name": format!("S{step}")})),
            9 => (
                "sch_add_power",
                json!({"name": "GND", "sheet": sheet, "at": [x, y]}),
            ),
            _ => ("redo", json!({})),
        };
        exec(&mut e, &mut conn, cmd, params);
        let d = e.document().unwrap();
        assert_eq!(conn.netlist(d), netlist(d), "step {step}: {cmd}");
    }
}

#[test]
fn get_netlist_command() {
    let (mut e, _) = sch_engine();
    common::run(
        &mut e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:R", "at": [50.8, 50.8], "properties": {"Reference": "R1"}}),
    );
    common::run(
        &mut e,
        "sch_add_net_label",
        json!({"kind": "local", "text": "IN", "at": [50.8, 46.99]}),
    );
    let n = common::run(&mut e, "sch_get_netlist", json!({}));
    assert_eq!(n["nets"][0]["name"], "/IN");
    assert_eq!(n["nets"][0]["pins"][0]["reference"], "R1");
    assert_eq!(n["parts"][0]["reference"], "R1");
    // The cached answer follows edits.
    common::run(&mut e, "undo", json!({}));
    let n = common::run(&mut e, "sch_get_netlist", json!({}));
    assert_eq!(n["nets"][0]["name"], "unconnected-(R1-Pad1)");
}

/// Spec budget: connectivity of a 500-symbol / 3000-wire sheet ≤ 20 ms,
/// and after one edit ≤ 20 ms (release build; CI runs it with
/// `--release -- --ignored`).
#[test]
#[cfg_attr(debug_assertions, ignore)]
fn connectivity_budget_3000_wires() {
    let mut b = B::new();
    let mut last = None;
    for i in 0..500 {
        let (x, y) = (12.7 * (i % 25) as f64, 20.32 * (i / 25) as f64);
        last = Some(b.r(&format!("R{i}"), p(x, y)));
        b.wire(&[p(x, y - 3.81), p(x, y - 6.35), p(x + 12.7, y - 6.35)]);
        b.wire(&[p(x, y + 3.81), p(x, y + 6.35), p(x + 12.7, y + 6.35)]);
        b.wire(&[p(x + 2.54, y), p(x + 5.08, y), p(x + 5.08, y + 2.54)]);
    }
    let wires = b
        .doc
        .entities
        .values()
        .filter(|e| matches!(e, Entity::Wire(_)))
        .count();
    assert_eq!(wires, 3000);
    let t = std::time::Instant::now();
    let mut c = Connectivity::build(&b.doc);
    let full = t.elapsed();
    let id = last.unwrap();
    if let Some(Entity::Symbol(s)) = b.doc.entities.get_mut(&id) {
        s.transform.at = s.transform.at + p(2.54, 0.0);
    }
    let t = std::time::Instant::now();
    c.update(&b.doc, &[idraft_core::model::Target::Entity(id)]);
    let one = t.elapsed();
    eprintln!("connectivity: full {full:?}, one edit {one:?}");
    assert!(full.as_millis() <= 20, "full solve took {full:?}");
    assert!(one.as_millis() <= 20, "update took {one:?}");
}
