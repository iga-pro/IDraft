//! Electrical rules check.
//!
//! ERC checks connections, not intent: it cannot tell a wrong value from a
//! right one.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::annotate::split_ref;
use super::connectivity::{Connectivity, PinRef, net_text};
use super::geom::{lib_of, on_interior, pin_points};
use super::model::LabelKind;
use super::units::{Nm, Pt, to_mm};
use crate::model::{Document, Entity, EntityId};

/// The rules.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RuleId {
    PinNotConnected,
    NoConnectConnected,
    PinConflict,
    PowerPinNotDriven,
    SinglePinNet,
    DuplicateReference,
    Unannotated,
    LabelNotConnected,
    GlobalLabelShape,
    HierLabelMismatch,
    WireDangling,
    MissingFootprint,
}

impl RuleId {
    pub const ALL: [RuleId; 12] = [
        RuleId::PinNotConnected,
        RuleId::NoConnectConnected,
        RuleId::PinConflict,
        RuleId::PowerPinNotDriven,
        RuleId::SinglePinNet,
        RuleId::DuplicateReference,
        RuleId::Unannotated,
        RuleId::LabelNotConnected,
        RuleId::GlobalLabelShape,
        RuleId::HierLabelMismatch,
        RuleId::WireDangling,
        RuleId::MissingFootprint,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RuleId::PinNotConnected => "pin_not_connected",
            RuleId::NoConnectConnected => "no_connect_connected",
            RuleId::PinConflict => "pin_conflict",
            RuleId::PowerPinNotDriven => "power_pin_not_driven",
            RuleId::SinglePinNet => "single_pin_net",
            RuleId::DuplicateReference => "duplicate_reference",
            RuleId::Unannotated => "unannotated",
            RuleId::LabelNotConnected => "label_not_connected",
            RuleId::GlobalLabelShape => "global_label_shape",
            RuleId::HierLabelMismatch => "hier_label_mismatch",
            RuleId::WireDangling => "wire_dangling",
            RuleId::MissingFootprint => "missing_footprint",
        }
    }

    pub fn default_level(self) -> Level {
        match self {
            RuleId::SinglePinNet
            | RuleId::LabelNotConnected
            | RuleId::WireDangling
            | RuleId::MissingFootprint => Level::Warning,
            _ => Level::Error,
        }
    }

    /// What the rule finds and how to fix it (English; the window has its
    /// own translations under `erc.<rule>`).
    pub fn explain(self) -> (&'static str, &'static str) {
        match self {
            RuleId::PinNotConnected => (
                "A pin with nothing attached is usually a forgotten wire; the part will not work as drawn.",
                "Wire the pin to its net, or put a no-connect flag on it if it is meant to stay unused.",
            ),
            RuleId::NoConnectConnected => (
                "A no-connect flag says the pin stays unused, yet something is connected to it.",
                "Remove the no-connect flag, or remove the wire or label on that pin.",
            ),
            RuleId::PinConflict => (
                "These pin types fight each other on one net, e.g. two outputs driving it at once.",
                "Check the circuit; if the connection is intended, change the level in the pin conflict matrix.",
            ),
            RuleId::PowerPinNotDriven => (
                "A power input pin is on a net that nothing supplies: no power output and no PWR_FLAG.",
                "Connect a supply (regulator output, connector) or, if the power comes from off the sheet, add a PWR_FLAG on that net.",
            ),
            RuleId::SinglePinNet => (
                "The net reaches only one pin, so the wire or label leads nowhere.",
                "Connect the net to the other pins it should reach, or remove the stray wire or label.",
            ),
            RuleId::DuplicateReference => (
                "Two parts share a reference; the board and the bill of materials cannot tell them apart.",
                "Run annotation or give one of the parts a different reference.",
            ),
            RuleId::Unannotated => (
                "The part has no number yet (R?), so it cannot go on the board or in the bill of materials.",
                "Run annotation (sch_annotate) or set the reference by hand.",
            ),
            RuleId::LabelNotConnected => (
                "The label sits on no wire or pin, so it names nothing.",
                "Move the label onto the end of a wire or a pin, or delete it.",
            ),
            RuleId::GlobalLabelShape => (
                "Global labels with one name disagree on the signal direction (input, output, …).",
                "Give every global label of this name the same shape.",
            ),
            RuleId::HierLabelMismatch => (
                "A hierarchical label has no matching pin on the sheet's box (or a pin has no label inside).",
                "Add the missing pin or label, or rename one of them so the names match.",
            ),
            RuleId::WireDangling => (
                "A wire end touches nothing; it may be meant to reach a pin or another wire.",
                "Extend the wire to its target or delete the loose piece.",
            ),
            RuleId::MissingFootprint => (
                "The part has no footprint, so it will not appear on the board.",
                "Choose a footprint in the part's Footprint field (library_search can suggest one).",
            ),
        }
    }
}

/// How a finding counts. `off` hides a rule (or, in the pin matrix, means
/// the pair is fine).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Error,
    Warning,
    Off,
}

/// KiCad's pin electrical types, in matrix order.
pub const PIN_TYPES: [&str; 12] = [
    "input",
    "output",
    "bidirectional",
    "tri_state",
    "passive",
    "free",
    "unspecified",
    "power_in",
    "power_out",
    "open_collector",
    "open_emitter",
    "no_connect",
];

pub fn pin_type_index(t: &str) -> usize {
    PIN_TYPES.iter().position(|x| *x == t).unwrap_or(6)
}

/// Which pairs of pin types may share a net (symmetric).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PinMatrix(pub [[Level; 12]; 12]);

impl Default for PinMatrix {
    /// KiCad's default pin conflict map.
    fn default() -> Self {
        use Level::{Error as E, Off as O, Warning as W};
        PinMatrix([
            //  in out bi  3s pas free uns pin pout oc  oe  nc
            [O, O, O, O, O, O, W, O, O, O, O, E], // input
            [O, E, O, W, O, O, W, O, E, E, E, E], // output
            [O, O, O, O, O, O, W, O, W, O, W, E], // bidirectional
            [O, W, O, O, O, O, W, W, E, W, W, E], // tri_state
            [O, O, O, O, O, O, W, O, O, O, O, E], // passive
            [O, O, O, O, O, O, O, O, O, O, O, E], // free
            [W, W, W, W, W, O, W, W, W, W, W, E], // unspecified
            [O, O, O, W, O, O, W, O, O, O, O, E], // power_in
            [O, E, W, E, O, O, W, O, E, E, E, E], // power_out
            [O, E, O, W, O, O, W, O, E, O, O, E], // open_collector
            [O, E, W, W, O, O, W, O, E, O, O, E], // open_emitter
            [E, E, E, E, E, E, E, E, E, E, E, E], // no_connect
        ])
    }
}

impl PinMatrix {
    pub fn get(&self, a: usize, b: usize) -> Level {
        self.0[a][b]
    }

    pub fn set(&mut self, a: usize, b: usize, l: Level) {
        self.0[a][b] = l;
        self.0[b][a] = l;
    }
}

/// A finding marked "intended", kept in the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Exclusion {
    /// The violation's id.
    pub id: String,
    pub rule: RuleId,
    pub objects: Vec<EntityId>,
    pub comment: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ErcSettings {
    #[serde(default)]
    pub levels: BTreeMap<RuleId, Level>,
    #[serde(default)]
    pub matrix: PinMatrix,
    #[serde(default)]
    pub exclusions: Vec<Exclusion>,
}

impl Default for ErcSettings {
    fn default() -> Self {
        Self {
            levels: RuleId::ALL
                .iter()
                .map(|r| (*r, r.default_level()))
                .collect(),
            matrix: PinMatrix::default(),
            exclusions: Vec::new(),
        }
    }
}

impl ErcSettings {
    pub fn level(&self, r: RuleId) -> Level {
        self.levels.get(&r).copied().unwrap_or(r.default_level())
    }
}

/// One finding.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Violation {
    /// Stable across runs: a hash of the rule and the objects.
    pub id: String,
    pub rule: RuleId,
    pub level: Level,
    pub sheet: EntityId,
    pub at: Pt,
    pub objects: Vec<EntityId>,
    /// English; the window builds its own text from `rule` and `params`.
    pub message: String,
    pub params: BTreeMap<String, String>,
    pub excluded: bool,
}

/// The result of a run.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ErcReport {
    /// Errors not excluded.
    pub errors: usize,
    /// Warnings not excluded.
    pub warnings: usize,
    pub violations: Vec<Violation>,
}

impl ErcReport {
    pub fn new(violations: Vec<Violation>) -> ErcReport {
        let count = |l: Level| {
            violations
                .iter()
                .filter(|v| v.level == l && !v.excluded)
                .count()
        };
        ErcReport {
            errors: count(Level::Error),
            warnings: count(Level::Warning),
            violations,
        }
    }
}

/// FNV-1a, 64 bits: small, stable across builds and platforms.
fn stable_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

struct Out<'a> {
    settings: &'a ErcSettings,
    list: Vec<Violation>,
}

impl Out<'_> {
    /// Adds a finding unless its rule is off. `key` tells apart findings of
    /// one rule on the same objects (a pin number, a wire end).
    #[allow(clippy::too_many_arguments)] // every field of the finding, named
    fn push(
        &mut self,
        rule: RuleId,
        level: Option<Level>,
        sheet: &EntityId,
        at: Pt,
        objects: Vec<EntityId>,
        key: &str,
        message: String,
        params: &[(&str, String)],
    ) {
        let rule_level = self.settings.level(rule);
        if rule_level == Level::Off {
            return;
        }
        let level = level.map_or(rule_level, |l| l.max(rule_level));
        let mut sorted: Vec<&str> = objects.iter().map(|o| o.0.as_str()).collect();
        sorted.sort();
        let id = format!(
            "erc-{:016x}",
            stable_hash(&format!("{}|{}|{key}", rule.name(), sorted.join(",")))
        );
        let excluded = self.settings.exclusions.iter().any(|x| x.id == id);
        self.list.push(Violation {
            id,
            rule,
            level,
            sheet: sheet.clone(),
            at,
            objects,
            message,
            params: params
                .iter()
                .map(|(k, v)| ((*k).to_string(), v.clone()))
                .collect(),
            excluded,
        });
    }
}

fn pin_name(p: &PinRef) -> String {
    format!("{}.{}", p.reference, p.number)
}

fn is_power_symbol(p: &PinRef) -> bool {
    p.reference.starts_with('#')
}

fn xy(p: Pt) -> String {
    format!("({}, {})", to_mm(p.x), to_mm(p.y))
}

/// Runs every rule.
pub fn check(doc: &Document, conn: &Connectivity, settings: &ErcSettings) -> Vec<Violation> {
    let mut out = Out {
        settings,
        list: Vec::new(),
    };
    nets(doc, conn, &mut out);
    references(doc, &mut out);
    labels(doc, conn, &mut out);
    wires(doc, &mut out);
    let mut list = out.list;
    list.sort_by(|a, b| {
        (a.level, a.rule, &a.sheet, a.at, &a.id).cmp(&(b.level, b.rule, &b.sheet, b.at, &b.id))
    });
    list
}

// ------------------------------------------------------------------- nets

fn nets(doc: &Document, conn: &Connectivity, out: &mut Out) {
    let _ = doc;
    for g in conn.nets() {
        if g.bus {
            continue;
        }
        let subs: Vec<(&EntityId, &super::connectivity::Subnet)> = g
            .members
            .iter()
            .filter_map(|(s, k)| conn.subnet(s, *k).map(|x| (s, x)))
            .filter(|(_, x)| !x.bus)
            .collect();
        let pins: Vec<(&EntityId, &PinRef)> = subs
            .iter()
            .flat_map(|(s, x)| x.pins.iter().map(move |p| (*s, p)))
            .collect();
        let has_nc = subs.iter().any(|(_, x)| !x.no_connects.is_empty());
        let has_wires_or_labels = subs
            .iter()
            .any(|(_, x)| !x.wires.is_empty() || !x.labels.is_empty() || !x.sheet_pins.is_empty());

        // 1. Unconnected pins.
        for (s, x) in &subs {
            let alone = x.pins.len() == 1
                && x.wires.is_empty()
                && x.labels.is_empty()
                && x.sheet_pins.is_empty()
                && x.no_connects.is_empty();
            if !alone {
                continue;
            }
            let p = &x.pins[0];
            if is_power_symbol(p)
                || p.electrical == "no_connect"
                || (p.hidden && p.electrical == "power_in")
            {
                continue;
            }
            out.push(
                RuleId::PinNotConnected,
                None,
                s,
                p.at,
                vec![p.symbol.clone()],
                &p.number,
                format!("Pin {} of {} is not connected", p.number, p.reference),
                &[("ref", p.reference.clone()), ("pin", p.number.clone())],
            );
        }

        // 2. No-connect flags on connected pins.
        for (s, x) in &subs {
            if x.no_connects.is_empty() {
                continue;
            }
            if pins.len() >= 2 || !x.labels.is_empty() || !x.sheet_pins.is_empty() {
                let mut objects = x.no_connects.clone();
                objects.extend(x.pins.iter().map(|p| p.symbol.clone()));
                let names: Vec<String> = pins.iter().map(|(_, p)| pin_name(p)).collect();
                let at = x.pins.first().map_or_else(
                    || match doc.entities.get(&x.no_connects[0]) {
                        Some(Entity::NoConnect(n)) => n.at,
                        _ => Pt::default(),
                    },
                    |p| p.at,
                );
                out.push(
                    RuleId::NoConnectConnected,
                    None,
                    s,
                    at,
                    objects,
                    "",
                    format!(
                        "No-connect flag on net {} that connects {}",
                        g.name,
                        names.join(", ")
                    ),
                    &[("net", g.name.clone()), ("pins", names.join(", "))],
                );
            }
        }

        // 3. Pin type conflicts: one finding per pair of types.
        let mut by_type: BTreeMap<usize, Vec<(&EntityId, &PinRef)>> = BTreeMap::new();
        for (s, p) in &pins {
            by_type
                .entry(pin_type_index(&p.electrical))
                .or_default()
                .push((s, p));
        }
        let types: Vec<usize> = by_type.keys().copied().collect();
        for (i, &a) in types.iter().enumerate() {
            for &b in &types[i..] {
                if a == b && by_type[&a].len() < 2 {
                    continue;
                }
                let level = settings_matrix(out).get(a, b);
                if level == Level::Off {
                    continue;
                }
                let (sa, pa) = by_type[&a][0];
                let pb = if a == b {
                    by_type[&b][1].1
                } else {
                    by_type[&b][0].1
                };
                let mut objects = vec![pa.symbol.clone()];
                if pb.symbol != pa.symbol {
                    objects.push(pb.symbol.clone());
                }
                out.push(
                    RuleId::PinConflict,
                    Some(level),
                    sa,
                    pa.at,
                    objects,
                    &format!("{}/{}|{}", PIN_TYPES[a], PIN_TYPES[b], g.name),
                    format!(
                        "Pin {} ({}) and pin {} ({}) are on one net {}",
                        pin_name(pa),
                        PIN_TYPES[a],
                        pin_name(pb),
                        PIN_TYPES[b],
                        g.name
                    ),
                    &[
                        ("a", pin_name(pa)),
                        ("a_type", PIN_TYPES[a].into()),
                        ("b", pin_name(pb)),
                        ("b_type", PIN_TYPES[b].into()),
                        ("net", g.name.clone()),
                    ],
                );
            }
        }

        // 4. Power inputs with no supply.
        let driven = pins.iter().any(|(_, p)| p.electrical == "power_out");
        if !driven && let Some((s, p)) = pins.iter().find(|(_, p)| p.electrical == "power_in") {
            out.push(
                RuleId::PowerPinNotDriven,
                None,
                s,
                p.at,
                vec![p.symbol.clone()],
                &g.name,
                format!(
                    "Power input {} on net {} has no supply (no power output or PWR_FLAG)",
                    pin_name(p),
                    g.name
                ),
                &[("pin", pin_name(p)), ("net", g.name.clone())],
            );
        }

        // 5. A net that reaches a single pin.
        if pins.len() == 1 && !has_nc && has_wires_or_labels {
            let (s, p) = pins[0];
            if !(p.hidden && p.electrical == "power_in") {
                out.push(
                    RuleId::SinglePinNet,
                    None,
                    s,
                    p.at,
                    vec![p.symbol.clone()],
                    &g.name,
                    format!("Net {} reaches only pin {}", g.name, pin_name(p)),
                    &[("net", g.name.clone()), ("pin", pin_name(p))],
                );
            }
        }
    }
}

fn settings_matrix<'a>(out: &'a Out) -> &'a PinMatrix {
    &out.settings.matrix
}

// ------------------------------------------------------------- references

fn references(doc: &Document, out: &mut Out) {
    let mut by_ref: BTreeMap<String, Vec<(EntityId, &super::model::SymbolInstance)>> =
        BTreeMap::new();
    let mut footprint_seen: BTreeSet<String> = BTreeSet::new();
    for (id, e) in &doc.entities {
        let Entity::Symbol(s) = e else { continue };
        let r = s.reference();
        let lib = lib_of(doc, s);
        let power = lib.is_some_and(|l| l.symbol.power) || r.starts_with('#');
        if split_ref(r).1.is_none() {
            out.push(
                RuleId::Unannotated,
                None,
                &s.sheet,
                s.transform.at,
                vec![id.clone()],
                "",
                format!("Part {r} at {} has no number", xy(s.transform.at)),
                &[("ref", r.to_string())],
            );
        } else {
            by_ref
                .entry(r.to_string())
                .or_default()
                .push((id.clone(), s));
        }
        let fp = s.field("Footprint").unwrap_or_default().trim();
        if !power && s.on_board && fp.is_empty() && footprint_seen.insert(r.to_string()) {
            out.push(
                RuleId::MissingFootprint,
                None,
                &s.sheet,
                s.transform.at,
                vec![id.clone()],
                "",
                format!("{r} has no footprint"),
                &[("ref", r.to_string())],
            );
        }
    }
    for (r, parts) in by_ref {
        if parts.len() < 2 {
            continue;
        }
        let libs: BTreeSet<&EntityId> = parts.iter().map(|(_, s)| &s.lib).collect();
        let groups: Vec<Vec<&(EntityId, &super::model::SymbolInstance)>> = if libs.len() > 1 {
            vec![parts.iter().collect()]
        } else {
            let mut by_unit: BTreeMap<u32, Vec<_>> = BTreeMap::new();
            for p in &parts {
                by_unit.entry(p.1.unit).or_default().push(p);
            }
            by_unit.into_values().filter(|v| v.len() > 1).collect()
        };
        for g in groups {
            let first = g[0].1;
            out.push(
                RuleId::DuplicateReference,
                None,
                &first.sheet,
                first.transform.at,
                g.iter().map(|(id, _)| id.clone()).collect(),
                "",
                format!("{} parts share the reference {r}", g.len()),
                &[("ref", r.clone()), ("count", g.len().to_string())],
            );
        }
    }
}

// ----------------------------------------------------------------- labels

fn labels(doc: &Document, conn: &Connectivity, out: &mut Out) {
    // 8. Labels on nothing.
    for g in conn.nets() {
        for (s, k) in &g.members {
            let Some(x) = conn.subnet(s, *k) else {
                continue;
            };
            if x.labels.is_empty()
                || !x.wires.is_empty()
                || !x.pins.is_empty()
                || !x.sheet_pins.is_empty()
            {
                continue;
            }
            for (id, _, text) in &x.labels {
                let at = match doc.entities.get(id) {
                    Some(Entity::Label(l)) => l.at,
                    _ => Pt::default(),
                };
                out.push(
                    RuleId::LabelNotConnected,
                    None,
                    s,
                    at,
                    vec![id.clone()],
                    "",
                    format!("Label {text} is not on a wire or pin"),
                    &[("label", text.clone())],
                );
            }
        }
    }

    // 9. Global labels of one name with different shapes.
    let mut globals: BTreeMap<&str, Vec<(&EntityId, &super::model::Label)>> = BTreeMap::new();
    for (id, e) in &doc.entities {
        if let Entity::Label(l) = e
            && l.kind == LabelKind::Global
        {
            globals.entry(l.text.as_str()).or_default().push((id, l));
        }
    }
    for (name, ls) in globals {
        let shapes: BTreeSet<_> = ls.iter().map(|(_, l)| format!("{:?}", l.shape)).collect();
        if shapes.len() < 2 {
            continue;
        }
        let first = ls[0].1;
        out.push(
            RuleId::GlobalLabelShape,
            None,
            &first.sheet,
            first.at,
            ls.iter().map(|(id, _)| (*id).clone()).collect(),
            "",
            format!("Global labels {name} have different shapes"),
            &[("label", name.to_string())],
        );
    }

    // 10. Hierarchical labels and sheet pins that do not pair up.
    let mut boxes: HashMap<&EntityId, (&EntityId, &super::model::SheetSymbol)> = HashMap::new();
    for (id, e) in &doc.entities {
        if let Entity::SheetSymbol(b) = e {
            boxes.insert(&b.child, (id, b));
        }
    }
    let mut hier: BTreeMap<&EntityId, Vec<(&EntityId, &super::model::Label)>> = BTreeMap::new();
    for (id, e) in &doc.entities {
        if let Entity::Label(l) = e
            && l.kind == LabelKind::Hierarchical
        {
            hier.entry(&l.sheet).or_default().push((id, l));
        }
    }
    for (sheet, ls) in &hier {
        let pins: BTreeSet<String> = boxes
            .get(sheet)
            .map(|(_, b)| b.pins.iter().map(|p| net_text(&p.name)).collect())
            .unwrap_or_default();
        for (id, l) in ls {
            if !pins.contains(&net_text(&l.text)) {
                out.push(
                    RuleId::HierLabelMismatch,
                    None,
                    sheet,
                    l.at,
                    vec![(*id).clone()],
                    "label",
                    format!(
                        "Hierarchical label {} has no matching pin on the sheet's box",
                        l.text
                    ),
                    &[("label", l.text.clone())],
                );
            }
        }
    }
    for (child, (box_id, b)) in &boxes {
        let names: BTreeSet<String> = hier
            .get(child)
            .map(|ls| ls.iter().map(|(_, l)| net_text(&l.text)).collect())
            .unwrap_or_default();
        for p in &b.pins {
            if !names.contains(&net_text(&p.name)) {
                out.push(
                    RuleId::HierLabelMismatch,
                    None,
                    &b.sheet,
                    p.at,
                    vec![(*box_id).clone()],
                    &p.name,
                    format!(
                        "Sheet pin {} has no hierarchical label inside the sheet",
                        p.name
                    ),
                    &[("label", p.name.clone())],
                );
            }
        }
    }
}

// ------------------------------------------------------------------ wires

/// Segments of one axis, by their fixed coordinate.
#[derive(Default)]
struct Axis(HashMap<Nm, Vec<(Pt, Pt, usize)>>);

fn wires(doc: &Document, out: &mut Out) {
    // Connection points per sheet, with how many things sit on each.
    let mut points: HashMap<(&EntityId, Pt), usize> = HashMap::new();
    let mut segs: Vec<(&EntityId, &EntityId, Pt, Pt)> = Vec::new();
    for (id, e) in &doc.entities {
        let Some(sheet) = e.sheet() else { continue };
        let mut add = |p: Pt| *points.entry((sheet, p)).or_default() += 1;
        match e {
            Entity::Symbol(s) => {
                if let Some(l) = lib_of(doc, s) {
                    for (_, p) in pin_points(s, l) {
                        add(p);
                    }
                }
            }
            Entity::Wire(w) => {
                add(w.a);
                add(w.b);
                segs.push((id, sheet, w.a, w.b));
            }
            Entity::Label(l) => add(l.at),
            Entity::Junction(j) => add(j.at),
            Entity::NoConnect(n) => add(n.at),
            Entity::BusEntry(b) => {
                add(b.at);
                add(b.at + b.size);
            }
            Entity::SheetSymbol(b) => {
                for p in &b.pins {
                    add(p.at);
                }
            }
            _ => {}
        }
    }
    let (mut h, mut v) = (Axis::default(), Axis::default());
    for (i, (_, sheet, a, b)) in segs.iter().enumerate() {
        let _ = sheet;
        if a.y == b.y {
            h.0.entry(a.y).or_default().push((*a, *b, i));
        } else if a.x == b.x {
            v.0.entry(a.x).or_default().push((*a, *b, i));
        }
    }
    let on_other = |i: usize, sheet: &EntityId, p: Pt| {
        let hit = |list: Option<&Vec<(Pt, Pt, usize)>>| {
            list.is_some_and(|l| {
                l.iter()
                    .any(|(a, b, j)| *j != i && segs[*j].1 == sheet && on_interior(p, *a, *b))
            })
        };
        hit(h.0.get(&p.y)) || hit(v.0.get(&p.x))
    };
    for (i, (id, sheet, a, b)) in segs.iter().enumerate() {
        for (end, p) in [("a", *a), ("b", *b)] {
            let n = points.get(&(*sheet, p)).copied().unwrap_or(0);
            // The end itself counts once (twice for a zero-length wire).
            let own = 1 + usize::from(a == b);
            if n > own || on_other(i, sheet, p) {
                continue;
            }
            out.push(
                RuleId::WireDangling,
                None,
                sheet,
                p,
                vec![(*id).clone()],
                end,
                format!("Wire end at {} is not connected", xy(p)),
                &[("at", xy(p))],
            );
        }
    }
}
