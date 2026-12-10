//! Which pins, wires and labels form one net (spec §8).
//!
//! Each sheet is solved on its own into subnets (union-find over wires,
//! pins, labels, sheet pins and junctions); subnets are then joined across
//! the schematic by names: local and hierarchical labels per sheet, global
//! labels and power symbols everywhere, sheet pins to their hierarchical
//! labels, bus members through hierarchical buses. [`Connectivity`] keeps
//! the per-sheet results and re-solves only the sheets an edit touched.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use schemars::JsonSchema;
use serde::Serialize;

use super::bus::{BusMembers, bus_members_with, expand_bus_with};
use super::geom::{lib_of, on_interior, unit_count, unit_matches};
use super::model::LabelKind;
use super::units::{Nm, Pt};
use crate::model::{Document, Entity, EntityId, Target};

// ------------------------------------------------------------------ output

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NetPin {
    pub symbol: EntityId,
    pub reference: String,
    /// Pin number.
    pub pin: String,
    /// Pin name (may be empty).
    pub name: String,
    /// KiCad electrical type.
    pub electrical: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Net {
    pub name: String,
    /// Other names the net carries (lower-priority labels).
    pub aliases: Vec<String>,
    /// Pins of parts (power symbols left out), by reference then number.
    pub pins: Vec<NetPin>,
    pub labels: Vec<EntityId>,
    pub sheets: Vec<EntityId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Part {
    pub symbol: EntityId,
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub lib_id: String,
    pub in_bom: bool,
    pub on_board: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, JsonSchema)]
pub struct Netlist {
    /// By name (natural order).
    pub nets: Vec<Net>,
    /// By reference (natural order); power symbols and flags left out.
    pub parts: Vec<Part>,
}

/// A net of the last solve (index into [`Connectivity::nets`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NetId(pub usize);

/// The whole netlist solved from scratch.
pub fn netlist(doc: &Document) -> Netlist {
    Connectivity::build(doc).netlist(doc)
}

/// Compares strings with digit runs as numbers: `R2` < `R10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.as_bytes(), b.as_bytes());
    loop {
        match (x.first(), y.first()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let n = x.iter().take_while(|c| c.is_ascii_digit()).count();
                let m = y.iter().take_while(|c| c.is_ascii_digit()).count();
                let (p, q) = (trim_zeros(&x[..n]), trim_zeros(&y[..m]));
                let o = p.len().cmp(&q.len()).then_with(|| p.cmp(q));
                if o != Ordering::Equal {
                    return o;
                }
                x = &x[n..];
                y = &y[m..];
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(d);
                }
                x = &x[1..];
                y = &y[1..];
            }
        }
    }
}

fn trim_zeros(d: &[u8]) -> &[u8] {
    let z = d.iter().take_while(|c| **c == b'0').count();
    &d[z.min(d.len().saturating_sub(1))..]
}

// -------------------------------------------------------------- per sheet

/// A pin as connectivity sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct PinRef {
    pub symbol: EntityId,
    pub reference: String,
    pub number: String,
    pub name: String,
    pub electrical: String,
    pub at: Pt,
    pub hidden: bool,
    /// The global net this pin forces: a power symbol's value (power input
    /// pins only, so `PWR_FLAG` names nothing), or the name of an invisible
    /// power input of a part (KiCad's implicit power nets).
    pub power_net: Option<String>,
    /// The unit letter KiCad adds to the reference (`A` for unit 1) when
    /// the part has several units; empty otherwise.
    pub unit_letter: String,
    /// Another pin of the same unit shows the same name with another number.
    pub name_repeats: bool,
}

/// The pin name KiCad shows: a lone `~` means none.
fn shown(name: &str) -> &str {
    if name == "~" { "" } else { name }
}

/// KiCad's unit letters: 1 → `A`, 26 → `Z`, 27 → `AA`.
fn unit_letter(mut unit: u32) -> String {
    let mut out = Vec::new();
    while unit > 0 {
        let u = (unit - 1) % 26;
        out.push(b'A' + u as u8);
        unit = (unit - u) / 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// A net name part as KiCad writes it: `/` would read as a sheet path.
fn escape_net(s: &str) -> String {
    s.chars()
        .filter(|c| *c != '\n' && *c != '\r')
        .map(|c| {
            if c == '/' {
                "{slash}".to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// A label's text as a net name part: KiCad writes `/` as `{slash}`, and
/// older files the bare `/`; both mean the same net.
pub(crate) fn net_text(text: &str) -> String {
    text.replace('/', "{slash}")
}

/// KiCad's default name for a net a pin drives (`SCH_PIN::GetDefaultNetName`).
fn default_net_name(p: &PinRef, unconnected: bool) -> String {
    let prefix = if unconnected {
        "unconnected-("
    } else {
        "Net-("
    };
    let name = shown(&p.name);
    let number = escape_net(&p.number);
    if !name.is_empty() && name != p.number {
        let pad = if unconnected || p.name_repeats {
            format!("-Pad{number}")
        } else {
            String::new()
        };
        format!(
            "{prefix}{}{}-{}{pad})",
            p.reference,
            p.unit_letter,
            escape_net(name)
        )
    } else {
        format!("{prefix}{}-Pad{number})", p.reference)
    }
}

/// Things joined on one sheet by geometry alone.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Subnet {
    /// Only bus segments (and their labels): carries bus members, not a net.
    pub bus: bool,
    pub pins: Vec<PinRef>,
    pub labels: Vec<(EntityId, LabelKind, String)>,
    /// `(sheet box, pin name)`.
    pub sheet_pins: Vec<(EntityId, String)>,
    pub no_connects: Vec<EntityId>,
    pub wires: Vec<EntityId>,
}

#[derive(Debug, Clone)]
enum Elem {
    Seg {
        id: EntityId,
        a: Pt,
        b: Pt,
        bus: bool,
    },
    Pin(PinRef),
    Label {
        id: EntityId,
        kind: LabelKind,
        text: String,
        at: Pt,
    },
    SheetPin {
        bx: EntityId,
        name: String,
        at: Pt,
    },
    Junction {
        at: Pt,
    },
    NoConnect {
        id: EntityId,
        at: Pt,
    },
}

impl Elem {
    fn points(&self) -> Vec<Pt> {
        match self {
            Elem::Seg { a, b, .. } => vec![*a, *b],
            Elem::Pin(p) => vec![p.at],
            Elem::Label { at, .. }
            | Elem::SheetPin { at, .. }
            | Elem::Junction { at }
            | Elem::NoConnect { at, .. } => vec![*at],
        }
    }
}

struct Uf(Vec<usize>);

impl Uf {
    fn new(n: usize) -> Uf {
        Uf((0..n).collect())
    }
    fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a.max(b)] = a.min(b);
        }
    }
    fn union_all(&mut self, items: &[usize]) {
        for w in items.windows(2) {
            self.union(w[0], w[1]);
        }
    }
}

/// Segments by axis, for "which segments pass through this point".
#[derive(Debug, Clone, Default)]
struct SegIndex {
    horiz: HashMap<Nm, Vec<(Nm, Nm, usize, bool)>>,
    vert: HashMap<Nm, Vec<(Nm, Nm, usize, bool)>>,
    diag: Vec<(Pt, Pt, usize, bool)>,
}

impl SegIndex {
    fn add(&mut self, a: Pt, b: Pt, v: usize, bus: bool) {
        if a.y == b.y {
            self.horiz
                .entry(a.y)
                .or_default()
                .push((a.x.min(b.x), a.x.max(b.x), v, bus));
        } else if a.x == b.x {
            self.vert
                .entry(a.x)
                .or_default()
                .push((a.y.min(b.y), a.y.max(b.y), v, bus));
        } else {
            self.diag.push((a, b, v, bus));
        }
    }

    /// Values of segments of the given kind with `p` strictly inside.
    fn interior(&self, p: Pt, bus: bool) -> Vec<usize> {
        let mut out = Vec::new();
        if let Some(v) = self.horiz.get(&p.y) {
            out.extend(
                v.iter()
                    .filter(|s| s.3 == bus && s.0 < p.x && p.x < s.1)
                    .map(|s| s.2),
            );
        }
        if let Some(v) = self.vert.get(&p.x) {
            out.extend(
                v.iter()
                    .filter(|s| s.3 == bus && s.0 < p.y && p.y < s.1)
                    .map(|s| s.2),
            );
        }
        out.extend(
            self.diag
                .iter()
                .filter(|s| s.3 == bus && on_interior(p, s.0, s.1))
                .map(|s| s.2),
        );
        out
    }
}

#[derive(Debug, Clone, Default)]
struct SheetGraph {
    subnets: Vec<Subnet>,
    /// Subnets with a member at a point, wire side first.
    points: HashMap<Pt, Vec<usize>>,
    /// Segments → subnet.
    segs: SegIndex,
}

fn pins_of(doc: &Document, id: &EntityId) -> Vec<PinRef> {
    let Some(Entity::Symbol(s)) = doc.entities.get(id) else {
        return vec![];
    };
    let Some(lib) = lib_of(doc, s) else {
        return vec![];
    };
    let reference = s.reference().to_string();
    let value = s.field("Value").unwrap_or_default().to_string();
    let power = lib.symbol.power;
    let unit_letter = if unit_count(&lib.symbol) > 1 {
        unit_letter(s.unit)
    } else {
        String::new()
    };
    let lib_pins: Vec<_> = lib
        .symbol
        .units
        .iter()
        .filter(|u| unit_matches(u.unit, u.body_style, s.unit, s.body_style))
        .flat_map(|u| &u.pins)
        .collect();
    lib_pins
        .iter()
        .map(|p| PinRef {
            symbol: id.clone(),
            reference: reference.clone(),
            number: p.number.clone(),
            name: p.name.clone(),
            electrical: p.electrical.clone(),
            at: s.transform.apply_lib([p.at[0], p.at[1]]),
            hidden: p.hidden,
            power_net: if power && p.electrical == "power_in" {
                Some(value.clone())
            } else if p.hidden && p.electrical == "power_in" && !p.name.is_empty() {
                Some(p.name.clone())
            } else {
                None
            },
            unit_letter: unit_letter.clone(),
            name_repeats: p.electrical != "no_connect"
                && lib_pins
                    .iter()
                    .any(|q| shown(&q.name) == shown(&p.name) && q.number != p.number),
        })
        .collect()
}

fn build_sheet(doc: &Document, sheet: &EntityId) -> (SheetGraph, Vec<EntityId>) {
    let mut elems: Vec<Elem> = Vec::new();
    let mut entities = Vec::new();
    for (id, e) in &doc.entities {
        if e.sheet() != Some(sheet) {
            continue;
        }
        entities.push(id.clone());
        match e {
            Entity::Wire(w) | Entity::Bus(w) => elems.push(Elem::Seg {
                id: id.clone(),
                a: w.a,
                b: w.b,
                bus: matches!(e, Entity::Bus(_)),
            }),
            Entity::Symbol(_) => elems.extend(pins_of(doc, id).into_iter().map(Elem::Pin)),
            Entity::Label(l) => elems.push(Elem::Label {
                id: id.clone(),
                kind: l.kind,
                text: net_text(&l.text),
                at: l.at,
            }),
            Entity::SheetSymbol(b) => elems.extend(b.pins.iter().map(|p| Elem::SheetPin {
                bx: id.clone(),
                name: net_text(&p.name),
                at: p.at,
            })),
            Entity::Junction(j) => elems.push(Elem::Junction { at: j.at }),
            Entity::NoConnect(n) => elems.push(Elem::NoConnect {
                id: id.clone(),
                at: n.at,
            }),
            _ => {}
        }
    }

    let mut segs = SegIndex::default();
    let mut at_point: BTreeMap<Pt, Vec<usize>> = BTreeMap::new();
    for (i, e) in elems.iter().enumerate() {
        if let Elem::Seg { a, b, bus, .. } = e {
            segs.add(*a, *b, i, *bus);
        }
        for p in e.points() {
            at_point.entry(p).or_default().push(i);
        }
    }

    let mut uf = Uf::new(elems.len());
    for (p, here) in &at_point {
        let (mut wire_side, mut bus_side, mut attached) = (Vec::new(), Vec::new(), Vec::new());
        let (mut junction, mut label) = (false, false);
        for &i in here {
            match &elems[i] {
                Elem::Seg { bus: false, .. } | Elem::Pin(_) => wire_side.push(i),
                Elem::Seg { bus: true, .. } => bus_side.push(i),
                Elem::Junction { .. } => {
                    junction = true;
                    attached.push(i);
                }
                Elem::Label { .. } => {
                    label = true;
                    attached.push(i);
                }
                _ => attached.push(i),
            }
        }
        // A junction joins segments passing through; a label joins the
        // segment it sits on when nothing ends there.
        if junction || (label && wire_side.is_empty()) {
            wire_side.extend(segs.interior(*p, false));
        }
        if junction || (label && wire_side.is_empty() && bus_side.is_empty()) {
            bus_side.extend(segs.interior(*p, true));
        }
        uf.union_all(&bus_side);
        if !wire_side.is_empty() {
            uf.union_all(&wire_side);
            for a in &attached {
                uf.union(wire_side[0], *a);
            }
        } else if !bus_side.is_empty() {
            for a in &attached {
                uf.union(bus_side[0], *a);
            }
        } else {
            uf.union_all(&attached);
        }
    }

    // Groups → subnets.
    let mut root_to_subnet: HashMap<usize, usize> = HashMap::new();
    let mut subnets: Vec<Subnet> = Vec::new();
    let elem_subnet: Vec<usize> = (0..elems.len())
        .map(|i| {
            let r = uf.find(i);
            *root_to_subnet.entry(r).or_insert_with(|| {
                subnets.push(Subnet::default());
                subnets.len() - 1
            })
        })
        .collect();
    let mut has_wire = vec![false; subnets.len()];
    let mut has_bus = vec![false; subnets.len()];
    for (i, e) in elems.iter().enumerate() {
        let k = elem_subnet[i];
        let s = &mut subnets[k];
        match e {
            Elem::Seg { id, bus, .. } => {
                s.wires.push(id.clone());
                if *bus {
                    has_bus[k] = true;
                } else {
                    has_wire[k] = true;
                }
            }
            Elem::Pin(p) => {
                s.pins.push(p.clone());
                has_wire[k] = true;
            }
            Elem::Label { id, kind, text, .. } => s.labels.push((id.clone(), *kind, text.clone())),
            Elem::SheetPin { bx, name, .. } => s.sheet_pins.push((bx.clone(), name.clone())),
            Elem::NoConnect { id, .. } => s.no_connects.push(id.clone()),
            Elem::Junction { .. } => {}
        }
    }
    for (k, s) in subnets.iter_mut().enumerate() {
        s.bus = has_bus[k] && !has_wire[k];
    }

    let mut graph = SheetGraph {
        subnets,
        ..Default::default()
    };
    for (i, e) in elems.iter().enumerate() {
        let k = elem_subnet[i];
        if let Elem::Seg { a, b, bus, .. } = e {
            graph.segs.add(*a, *b, k, *bus);
        }
        for p in e.points() {
            let v = graph.points.entry(p).or_default();
            if !v.contains(&k) {
                if graph.subnets[k].bus {
                    v.push(k);
                } else {
                    v.insert(0, k);
                }
            }
        }
    }
    (graph, entities)
}

// --------------------------------------------------------- across sheets

/// A net of the whole schematic: subnets joined by names.
#[derive(Debug, Clone, PartialEq)]
pub struct NetGroup {
    pub name: String,
    pub aliases: Vec<String>,
    /// `(sheet, subnet)`.
    pub members: Vec<(EntityId, usize)>,
    /// Only bus subnets: not part of the netlist.
    pub bus: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Key {
    Local(EntityId, String),
    Global(String),
}

/// Per-sheet connectivity kept between edits.
#[derive(Debug, Default)]
pub struct Connectivity {
    sheets: BTreeMap<EntityId, SheetGraph>,
    /// Which sheet each entity was on at the last solve.
    entity_sheet: HashMap<EntityId, EntityId>,
    groups: Vec<NetGroup>,
    group_of: HashMap<(EntityId, usize), usize>,
}

impl Connectivity {
    /// Solves every sheet.
    pub fn build(doc: &Document) -> Connectivity {
        let mut c = Connectivity::default();
        let all: Vec<EntityId> = sheets_of(doc);
        for s in all {
            c.solve_sheet(doc, &s);
        }
        c.join(doc);
        c
    }

    /// Re-solves the sheets touched by `changed`, then re-joins names.
    pub fn update(&mut self, doc: &Document, changed: &[Target]) {
        if changed.is_empty() {
            return;
        }
        let mut dirty: BTreeSet<EntityId> = BTreeSet::new();
        for t in changed {
            let Target::Entity(id) = t else { continue };
            if let Some(s) = self.entity_sheet.get(id) {
                dirty.insert(s.clone());
            }
            match doc.entities.get(id) {
                Some(Entity::Sheet(_)) => {
                    dirty.insert(id.clone());
                }
                Some(Entity::LibSymbol(_)) => {
                    for e in doc.entities.values() {
                        if let Entity::Symbol(s) = e
                            && &s.lib == id
                        {
                            dirty.insert(s.sheet.clone());
                        }
                    }
                }
                Some(e) => {
                    if let Some(s) = e.sheet() {
                        dirty.insert(s.clone());
                    }
                }
                None => {
                    dirty.insert(id.clone()); // maybe a removed sheet
                }
            }
        }
        for s in dirty {
            if matches!(doc.entities.get(&s), Some(Entity::Sheet(_))) {
                self.solve_sheet(doc, &s);
            } else if self.sheets.remove(&s).is_some() {
                self.entity_sheet.retain(|_, v| *v != s);
            }
        }
        self.join(doc);
    }

    fn solve_sheet(&mut self, doc: &Document, sheet: &EntityId) {
        let (g, entities) = build_sheet(doc, sheet);
        self.entity_sheet.retain(|_, v| v != sheet);
        for e in entities {
            self.entity_sheet.insert(e, sheet.clone());
        }
        self.sheets.insert(sheet.clone(), g);
    }

    /// Joins subnets across sheets by names and names the nets.
    fn join(&mut self, doc: &Document) {
        let mut index: Vec<(EntityId, usize)> = Vec::new();
        for (s, g) in &self.sheets {
            for k in 0..g.subnets.len() {
                index.push((s.clone(), k));
            }
        }
        let n = index.len();
        let mut keys: HashMap<Key, usize> = HashMap::new();
        let aliases = doc
            .entities
            .values()
            .find_map(|e| match e {
                Entity::SchematicSettings(s) => Some(s.bus_aliases.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let expand_bus = |name: &str| expand_bus_with(name, &aliases);
        let mut uf = Uf::new(n);
        let mut key = |k: Key, uf: &mut Uf| -> usize {
            let next = n + keys.len();
            let id = *keys.entry(k).or_insert(next);
            if id == uf.0.len() {
                uf.0.push(id);
            }
            id
        };
        let paths = sheet_paths(doc);
        // Names a bus label gives its members, by key node: KiCad names a
        // net after them even where no wire carries the member.
        let mut member_names: Vec<(usize, Cand)> = Vec::new();
        let mut at = 0;
        let mut pos: HashMap<(EntityId, usize), usize> = HashMap::new();
        for (s, g) in &self.sheets {
            let (path, depth) = paths.get(s).cloned().unwrap_or_else(|| ("/".into(), 0));
            for (k, sub) in g.subnets.iter().enumerate() {
                let me = at;
                at += 1;
                pos.insert((s.clone(), k), me);
                for (_, kind, text) in &sub.labels {
                    let kk = match kind {
                        LabelKind::Global => Key::Global(text.clone()),
                        _ => Key::Local(s.clone(), text.clone()),
                    };
                    let kid = key(kk, &mut uf);
                    uf.union(me, kid);
                    let Some(members) = sub.bus.then(|| expand_bus(text)).flatten() else {
                        continue;
                    };
                    for m in members {
                        let a = key(Key::Local(s.clone(), m.clone()), &mut uf);
                        let cand = match kind {
                            LabelKind::Global => {
                                let b = key(Key::Global(m.clone()), &mut uf);
                                uf.union(a, b);
                                (CLASS_GLOBAL, 0, m)
                            }
                            LabelKind::Local => (CLASS_LOCAL, depth, format!("{path}{m}")),
                            LabelKind::Hierarchical => (CLASS_HIER, depth, format!("{path}{m}")),
                        };
                        member_names.push((a, cand));
                    }
                }
                for p in &sub.pins {
                    if let Some(name) = &p.power_net {
                        let kid = key(Key::Global(name.clone()), &mut uf);
                        uf.union(me, kid);
                        // KiCad: a label of the power's name on its sheet
                        // is on the power net.
                        let local = key(Key::Local(s.clone(), name.clone()), &mut uf);
                        uf.union(me, local);
                    }
                }
            }
        }
        // Sheet pins ↔ hierarchical labels of the child sheet, and the
        // members of everything on one bus joined as KiCad pairs them: each
        // label's and sheet pin's members meet those of the bus's driver,
        // its strongest label (else its first sheet pin).
        let mut bus_drivers: Vec<(usize, Cand, MemberNames)> = Vec::new();
        for (sheet, g) in &self.sheets {
            let (path, depth) = paths.get(sheet).cloned().unwrap_or_else(|| ("/".into(), 0));
            for (k, sub) in g.subnets.iter().enumerate() {
                let me = pos[&(sheet.clone(), k)];
                let mut entries: Vec<BusEntry> = Vec::new();
                for (_, kind, text) in sub.labels.iter().filter(|_| sub.bus) {
                    let Some(bus) = bus_members_with(text, &aliases) else {
                        continue;
                    };
                    let cand = match kind {
                        LabelKind::Global => (CLASS_GLOBAL, 0, text.clone()),
                        LabelKind::Local => (CLASS_LOCAL, depth, format!("{path}{text}")),
                        LabelKind::Hierarchical => (CLASS_HIER, depth, format!("{path}{text}")),
                    };
                    let keys = bus
                        .members
                        .iter()
                        .map(|m| key(Key::Local(sheet.clone(), m.net.clone()), &mut uf))
                        .collect();
                    entries.push((Some((cand, *kind)), bus, keys));
                }
                let labelled = !entries.is_empty();
                for (bx, name) in &sub.sheet_pins {
                    let Some(Entity::SheetSymbol(b)) = doc.entities.get(bx) else {
                        continue;
                    };
                    let kid = key(Key::Local(b.child.clone(), name.clone()), &mut uf);
                    uf.union(me, kid);
                    let Some(bus) = bus_members_with(name, &aliases) else {
                        continue;
                    };
                    let mut keys = Vec::new();
                    for m in &bus.members {
                        let a = key(Key::Local(b.child.clone(), m.net.clone()), &mut uf);
                        if !labelled {
                            // An unlabelled bus carries the pin's members
                            // by name, for labels on its bus entries.
                            let c = key(Key::Local(sheet.clone(), m.net.clone()), &mut uf);
                            uf.union(a, c);
                        }
                        keys.push(a);
                    }
                    entries.push((None, bus, keys));
                }
                let Some(d) = entries
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| e.0.as_ref().map(|c| (&c.0, i)))
                    .min()
                    .map(|(_, i)| i)
                    .or((!entries.is_empty()).then_some(0))
                else {
                    continue;
                };
                let (driver, dbus, dkeys) = &entries[d];
                for (i, (_, bus, keys)) in entries.iter().enumerate() {
                    if i == d {
                        continue;
                    }
                    for (m, &a) in bus.members.iter().zip(keys) {
                        let found = dbus.members.iter().position(|dm| dbus.pairs(bus, dm, m));
                        if let Some(j) = found {
                            uf.union(a, dkeys[j]);
                        }
                    }
                }
                if let Some((cand, kind)) = driver {
                    let names = dbus
                        .members
                        .iter()
                        .zip(dkeys)
                        .map(|(m, &a)| {
                            let name = match kind {
                                LabelKind::Global => m.net.clone(),
                                _ => format!("{path}{}", m.net),
                            };
                            (a, name)
                        })
                        .collect();
                    bus_drivers.push((me, cand.clone(), names));
                }
            }
        }

        let mut by_root: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in 0..n {
            by_root.entry(uf.find(i)).or_default().push(i);
        }
        let mut extra: HashMap<usize, Vec<Cand>> = HashMap::new();
        for (node, cand) in member_names {
            extra.entry(uf.find(node)).or_default().push(cand);
        }
        // KiCad names a bus member's net after the member of its bus, the
        // bus named by its strongest label across the hierarchy.
        let mut best_bus: HashMap<usize, (Cand, MemberNames)> = HashMap::new();
        for (me, cand, names) in bus_drivers {
            let slot = best_bus
                .entry(uf.find(me))
                .or_insert_with(|| (cand.clone(), names.clone()));
            if cand < slot.0 {
                *slot = (cand, names);
            }
        }
        let mut forced: HashMap<usize, (Cand, String)> = HashMap::new();
        for (cand, names) in best_bus.into_values() {
            for (node, name) in names {
                let slot = forced
                    .entry(uf.find(node))
                    .or_insert_with(|| (cand.clone(), name.clone()));
                if cand < slot.0 {
                    *slot = (cand.clone(), name);
                }
            }
        }
        self.groups.clear();
        self.group_of.clear();
        for (root, members) in by_root {
            let members: Vec<(EntityId, usize)> =
                members.into_iter().map(|i| index[i].clone()).collect();
            let subs: Vec<(&EntityId, &Subnet)> = members
                .iter()
                .map(|(s, k)| (s, &self.sheets[s].subnets[*k]))
                .collect();
            let bus = subs.iter().all(|(_, s)| s.bus);
            let (name, aliases) = name_group(
                &subs,
                &paths,
                extra.get(&root).map(Vec::as_slice).unwrap_or(&[]),
                forced.get(&root).map(|(_, n)| n.as_str()),
            );
            let gi = self.groups.len();
            for m in &members {
                self.group_of.insert(m.clone(), gi);
            }
            self.groups.push(NetGroup {
                name,
                aliases,
                members,
                bus,
            });
        }
    }

    /// Nets of the last solve, buses included.
    pub fn nets(&self) -> &[NetGroup] {
        &self.groups
    }

    /// A subnet of a sheet.
    pub fn subnet(&self, sheet: &EntityId, k: usize) -> Option<&Subnet> {
        self.sheets.get(sheet).and_then(|g| g.subnets.get(k))
    }

    /// The net at a point of a sheet: a wire, pin, label or sheet pin there.
    pub fn net_of(&self, sheet: &EntityId, pt: Pt) -> Option<NetId> {
        let g = self.sheets.get(sheet)?;
        let k = match g.points.get(&pt).and_then(|v| v.first()) {
            Some(k) => *k,
            None => *g
                .segs
                .interior(pt, false)
                .first()
                .or(g.segs.interior(pt, true).first())?,
        };
        self.group_of.get(&(sheet.clone(), k)).map(|i| NetId(*i))
    }

    /// The netlist of the last solve.
    pub fn netlist(&self, doc: &Document) -> Netlist {
        let mut nets = Vec::new();
        for g in &self.groups {
            if g.bus {
                continue;
            }
            let mut pins: Vec<NetPin> = Vec::new();
            let mut labels = Vec::new();
            let mut sheets = Vec::new();
            for (s, k) in &g.members {
                let sub = &self.sheets[s].subnets[*k];
                if sub.bus {
                    continue;
                }
                for p in &sub.pins {
                    if p.reference.starts_with('#')
                        || pins.iter().any(|q| {
                            q.reference == p.reference
                                && q.pin == p.number
                                && !p.reference.ends_with('?')
                        })
                    {
                        continue;
                    }
                    pins.push(NetPin {
                        symbol: p.symbol.clone(),
                        reference: p.reference.clone(),
                        pin: p.number.clone(),
                        name: p.name.clone(),
                        electrical: p.electrical.clone(),
                    });
                }
                labels.extend(sub.labels.iter().map(|l| l.0.clone()));
                if !sheets.contains(s) {
                    sheets.push(s.clone());
                }
            }
            if g.name.is_empty() {
                continue;
            }
            pins.sort_by(|a, b| {
                natural_cmp(&a.reference, &b.reference)
                    .then_with(|| natural_cmp(&a.pin, &b.pin))
                    .then_with(|| a.symbol.cmp(&b.symbol))
            });
            labels.sort();
            sheets.sort();
            nets.push(Net {
                name: g.name.clone(),
                aliases: g.aliases.clone(),
                pins,
                labels,
                sheets,
            });
        }
        nets.sort_by(|a, b| natural_cmp(&a.name, &b.name).then_with(|| a.labels.cmp(&b.labels)));
        Netlist {
            nets,
            parts: parts(doc),
        }
    }
}

fn sheets_of(doc: &Document) -> Vec<EntityId> {
    doc.entities
        .iter()
        .filter(|(_, e)| matches!(e, Entity::Sheet(_)))
        .map(|(id, _)| id.clone())
        .collect()
}

/// `(path, depth)` of every sheet: `/` for the root, `/Power/` below it.
fn sheet_paths(doc: &Document) -> HashMap<EntityId, (String, usize)> {
    let mut out = HashMap::new();
    for id in sheets_of(doc) {
        let mut names = Vec::new();
        let mut cur = Some(id.clone());
        let mut guard = 0;
        while let Some(c) = cur {
            let Some(Entity::Sheet(s)) = doc.entities.get(&c) else {
                break;
            };
            if s.parent.is_none() || guard > 64 {
                break;
            }
            names.push(s.name.clone());
            cur = s.parent.clone();
            guard += 1;
        }
        names.reverse();
        let path = if names.is_empty() {
            "/".to_string()
        } else {
            format!("/{}/", names.join("/"))
        };
        out.insert(id, (path, names.len()));
    }
    out
}

/// A name a net could take: `(class, sheet depth, name)`, best first.
type Cand = (u8, usize, String);
/// Bus member key nodes with the names they give their nets.
type MemberNames = Vec<(usize, String)>;
/// A label (with its candidate name) or sheet pin on a bus: its members
/// and their key nodes.
type BusEntry = (Option<(Cand, LabelKind)>, BusMembers, Vec<usize>);
const CLASS_POWER: u8 = 0;
const CLASS_GLOBAL: u8 = 1;
const CLASS_LOCAL: u8 = 2;
const CLASS_HIER: u8 = 3;

/// Name and aliases, after KiCad: power, then global, local, hierarchical
/// labels (shallower sheets first), bus members named by bus labels
/// (`extra`) among them; without labels `Net-(R1-Pad1)` or a pin's name.
/// A net on a bus member takes the member's name (`bus_member`) unless a
/// power or global name is on it.
fn name_group(
    subs: &[(&EntityId, &Subnet)],
    paths: &HashMap<EntityId, (String, usize)>,
    extra: &[Cand],
    bus_member: Option<&str>,
) -> (String, Vec<String>) {
    let mut cands: Vec<Cand> = extra.to_vec();
    let mut pins: Vec<&PinRef> = Vec::new();
    for (s, sub) in subs {
        let (path, depth) = paths.get(*s).cloned().unwrap_or_else(|| ("/".into(), 0));
        for p in &sub.pins {
            if let Some(n) = &p.power_net {
                cands.push((CLASS_POWER, 0, n.clone()));
            }
            pins.push(p);
        }
        if sub.bus {
            continue;
        }
        for (_, kind, text) in &sub.labels {
            match kind {
                LabelKind::Global => cands.push((CLASS_GLOBAL, 0, text.clone())),
                LabelKind::Local => cands.push((CLASS_LOCAL, depth, format!("{path}{text}"))),
                LabelKind::Hierarchical => cands.push((CLASS_HIER, depth, format!("{path}{text}"))),
            }
        }
    }
    // Like KiCad, equal candidates compare as plain strings (`R10` < `R2`).
    cands.sort();
    let mut names: Vec<String> = Vec::new();
    // A bus member's name gives way only to power and global names.
    if let Some(m) = bus_member.filter(|_| cands.first().is_none_or(|c| c.0 > CLASS_GLOBAL)) {
        names.push(m.to_string());
    }
    for (_, _, n) in cands {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    if !names.is_empty() {
        let name = names.remove(0);
        return (name, names);
    }
    // KiCad: a no-connect flag or a lone pin makes the name `unconnected-`;
    // names without `-Pad` win, then the smallest as a plain string.
    let flagged = subs.iter().any(|(_, sub)| !sub.no_connects.is_empty()) || pins.len() == 1;
    // Power symbols (a PWR_FLAG's pin) name nothing while a part is there.
    let parts: Vec<&PinRef> = pins
        .iter()
        .copied()
        .filter(|p| !p.reference.starts_with('#'))
        .collect();
    let best = if parts.is_empty() { &pins } else { &parts }
        .iter()
        .map(|p| default_net_name(p, flagged || p.electrical == "no_connect"))
        .min_by(|a, b| {
            a.contains("-Pad")
                .cmp(&b.contains("-Pad"))
                .then_with(|| a.cmp(b))
        });
    (best.unwrap_or_default(), vec![])
}

fn parts(doc: &Document) -> Vec<Part> {
    let mut out: Vec<(u32, Part)> = Vec::new();
    for (id, e) in &doc.entities {
        let Entity::Symbol(s) = e else { continue };
        let reference = s.reference().to_string();
        if reference.starts_with('#') {
            continue;
        }
        let lib_id = lib_of(doc, s).map(|l| l.lib_id.clone()).unwrap_or_default();
        let part = Part {
            symbol: id.clone(),
            reference: reference.clone(),
            value: s.field("Value").unwrap_or_default().to_string(),
            footprint: s.field("Footprint").unwrap_or_default().to_string(),
            lib_id,
            in_bom: s.in_bom,
            on_board: s.on_board,
        };
        let same = (!reference.ends_with('?'))
            .then(|| out.iter_mut().find(|(_, p)| p.reference == reference))
            .flatten();
        match same {
            Some(slot) if s.unit < slot.0 => *slot = (s.unit, part),
            Some(_) => {}
            None => out.push((s.unit, part)),
        }
    }
    let mut parts: Vec<Part> = out.into_iter().map(|(_, p)| p).collect();
    parts.sort_by(|a, b| {
        natural_cmp(&a.reference, &b.reference).then_with(|| a.symbol.cmp(&b.symbol))
    });
    parts
}
