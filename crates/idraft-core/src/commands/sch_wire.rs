//! Wires, buses, bus entries, junctions, no-connect flags, net labels and
//! text; automatic junctions; hierarchical labels ↔ sheet pins.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::sch::{invalid, not_found, target_sheet};
use crate::engine::Ctx;
use crate::error::CoreError;
use crate::model::{Document, Entity, EntityId, Recorder};
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::geom::{lib_of, on_interior, pin_points};
use crate::schematic::model::{
    BusEntry, Junction, Label, LabelKind, LabelShape, NoConnect, SheetPin, Text, Wire,
};
use crate::schematic::units::{Nm, Pt, Rot, mm};

const MAX_TEXT_CHARS: usize = 200;
/// Spacing of sheet pins on a sheet box edge.
const PIN_PITCH: Nm = 2_540_000;

// ------------------------------------------------------------ wire logic

/// Wires or buses: they never connect to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Wire,
    Bus,
}

fn as_kind(e: &Entity, kind: Kind) -> Option<&Wire> {
    match (e, kind) {
        (Entity::Wire(w), Kind::Wire) | (Entity::Bus(w), Kind::Bus) => Some(w),
        _ => None,
    }
}

fn make(kind: Kind, w: Wire) -> Entity {
    match kind {
        Kind::Wire => Entity::Wire(w),
        Kind::Bus => Entity::Bus(w),
    }
}

/// Segments of one kind on a sheet.
fn segments(doc: &Document, sheet: &EntityId, kind: Kind) -> Vec<(EntityId, Wire)> {
    doc.entities
        .iter()
        .filter_map(|(id, e)| as_kind(e, kind).map(|w| (id.clone(), w.clone())))
        .filter(|(_, w)| &w.sheet == sheet)
        .collect()
}

fn junction_at(doc: &Document, sheet: &EntityId, at: Pt) -> bool {
    doc.entities
        .values()
        .any(|e| matches!(e, Entity::Junction(j) if &j.sheet == sheet && j.at == at))
}

/// How many wire ends (and, for wires, pins and sheet pins) meet at `at`.
fn ends_at(doc: &Document, sheet: &EntityId, kind: Kind, at: Pt) -> usize {
    let mut n = 0;
    for e in doc.entities.values() {
        if e.sheet() != Some(sheet) {
            continue;
        }
        if let Some(w) = as_kind(e, kind) {
            n += usize::from(w.a == at) + usize::from(w.b == at);
            continue;
        }
        if kind == Kind::Bus {
            continue;
        }
        match e {
            Entity::Symbol(s) => {
                if let Some(l) = lib_of(doc, s) {
                    n += pin_points(s, l).iter().filter(|(_, p)| *p == at).count();
                }
            }
            Entity::SheetSymbol(b) => n += b.pins.iter().filter(|p| p.at == at).count(),
            _ => {}
        }
    }
    n
}

/// Splits segment `id` at `at` (a point of its interior); returns the new half.
fn split(rec: &mut Recorder, id: &EntityId, kind: Kind, at: Pt) -> Result<EntityId, CoreError> {
    let Some(w) = rec
        .doc()
        .entities
        .get(id)
        .and_then(|e| as_kind(e, kind))
        .cloned()
    else {
        return Err(not_found(format!("wire {} not found", id.0)));
    };
    rec.update(id, |e| {
        if let Entity::Wire(x) | Entity::Bus(x) = e {
            x.b = at;
        }
    })?;
    Ok(rec.insert(make(
        kind,
        Wire {
            sheet: w.sheet,
            a: at,
            b: w.b,
        },
    )))
}

fn add_junction(rec: &mut Recorder, sheet: &EntityId, at: Pt, out: &mut Vec<EntityId>) {
    if !junction_at(rec.doc(), sheet, at) {
        out.push(rec.insert(Entity::Junction(Junction {
            sheet: sheet.clone(),
            at,
        })));
    }
}

/// Segments drawn through `points` and their junctions.
pub(crate) struct Drawn {
    pub ids: Vec<EntityId>,
    pub junctions: Vec<EntityId>,
}

/// Checks that consecutive points step horizontally or vertically; drops
/// repeated points.
pub(crate) fn orthogonal_path(points: &[Pt]) -> Result<Vec<Pt>, CoreError> {
    if points.len() < 2 {
        return Err(invalid("a wire needs at least two points"));
    }
    let mut path: Vec<Pt> = Vec::new();
    for (i, q) in points.iter().enumerate() {
        if let Some(last) = path.last() {
            if last == q {
                continue;
            }
            if last.x != q.x && last.y != q.y {
                return Err(invalid(format!(
                    "the step to point {i} is diagonal; wires run horizontally or vertically"
                )));
            }
        }
        path.push(*q);
    }
    if path.len() < 2 {
        return Err(invalid("all points are the same"));
    }
    Ok(path)
}

/// Draws segments through `path` (already checked) and applies the
/// junction rule: a new end on another segment's interior splits it and
/// gets a junction, as does an existing end on a new segment's interior;
/// three or more ends (or pins) meeting get a junction.
pub(crate) fn draw(
    rec: &mut Recorder,
    sheet: &EntityId,
    kind: Kind,
    path: &[Pt],
) -> Result<Drawn, CoreError> {
    let old: Vec<(EntityId, Wire)> = segments(rec.doc(), sheet, kind);
    let mut ids: Vec<EntityId> = path
        .windows(2)
        .map(|w| {
            rec.insert(make(
                kind,
                Wire {
                    sheet: sheet.clone(),
                    a: w[0],
                    b: w[1],
                },
            ))
        })
        .collect();
    let mut junctions = Vec::new();
    let ends: BTreeSet<Pt> = [path[0], path[path.len() - 1]].into_iter().collect();

    // New ends on old interiors.
    for &at in &ends {
        if let Some((oid, _)) = old.iter().find(|(_, w)| on_interior(at, w.a, w.b)) {
            split(rec, oid, kind, at)?;
            add_junction(rec, sheet, at, &mut junctions);
        }
    }
    // Old ends on new interiors.
    let old_ends: BTreeSet<Pt> = old.iter().flat_map(|(_, w)| [w.a, w.b]).collect();
    for at in old_ends {
        let hit = ids.iter().find(|id| {
            rec.doc()
                .entities
                .get(*id)
                .and_then(|e| as_kind(e, kind))
                .is_some_and(|w| on_interior(at, w.a, w.b))
        });
        if let Some(id) = hit.cloned() {
            let half = split(rec, &id, kind, at)?;
            ids.push(half);
            add_junction(rec, sheet, at, &mut junctions);
        }
    }
    // Three or more ends meeting.
    for &at in &ends {
        if ends_at(rec.doc(), sheet, kind, at) >= 3 {
            add_junction(rec, sheet, at, &mut junctions);
        }
    }
    Ok(Drawn { ids, junctions })
}

// ------------------------------------------------------ hierarchical pins

/// Makes the pins of the box of `sheet` (on its parent) match the names of
/// the hierarchical labels on `sheet`: missing names get a pin in the next
/// free slot on the box edge, names without labels lose theirs. Pins that
/// stay keep their place.
pub(crate) fn sync_sheet_pins(rec: &mut Recorder, sheet: &EntityId) -> Result<(), CoreError> {
    let Some((box_id, b)) = rec.doc().entities.iter().find_map(|(id, e)| match e {
        Entity::SheetSymbol(b) if &b.child == sheet => Some((id.clone(), b.clone())),
        _ => None,
    }) else {
        return Ok(());
    };
    let mut labels: Vec<(String, LabelShape)> = Vec::new();
    for e in rec.doc().entities.values() {
        if let Entity::Label(l) = e
            && &l.sheet == sheet
            && l.kind == LabelKind::Hierarchical
            && !labels.iter().any(|(n, _)| *n == l.text)
        {
            labels.push((l.text.clone(), l.shape));
        }
    }
    labels.sort_by(|a, b| a.0.cmp(&b.0));
    let mut b2 = b.clone();
    b2.pins.retain(|p| labels.iter().any(|(n, _)| *n == p.name));
    for (name, shape) in labels {
        if b2.pins.iter().any(|p| p.name == name) {
            continue;
        }
        let at = free_slot(&mut b2);
        b2.pins.push(SheetPin { name, shape, at });
    }
    if b2 != b {
        rec.update(&box_id, |e| *e = Entity::SheetSymbol(b2))?;
    }
    Ok(())
}

/// The next free pin place: left edge top to bottom, then the right edge;
/// when both are full the box grows by one pitch.
fn free_slot(b: &mut crate::schematic::model::SheetSymbol) -> Pt {
    loop {
        let rows = (b.size.y - 1) / PIN_PITCH;
        for x in [b.at.x, b.at.x + b.size.x] {
            for k in 1..=rows {
                let at = Pt::new(x, b.at.y + k * PIN_PITCH);
                if !b.pins.iter().any(|p| p.at == at) {
                    return at;
                }
            }
        }
        b.size.y += PIN_PITCH;
    }
}

/// Sheets whose hierarchical labels are among `ids`.
pub(crate) fn hier_label_sheets(doc: &Document, ids: &[EntityId]) -> BTreeSet<EntityId> {
    ids.iter()
        .filter_map(|id| match doc.entities.get(id) {
            Some(Entity::Label(l)) if l.kind == LabelKind::Hierarchical => Some(l.sheet.clone()),
            _ => None,
        })
        .collect()
}

// --------------------------------------------------------------- commands

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddWireParams {
    /// Sheet to draw on. Omit for the root sheet.
    #[serde(default)]
    pub sheet: Option<EntityId>,
    /// Two or more `[x, y]` mm points; each step is horizontal or vertical.
    pub points: Vec<Pt>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AddWireResult {
    /// One segment per step (a segment split by a junction counts twice).
    pub ids: Vec<EntityId>,
    /// Junctions added where the new segments meet others.
    pub junctions: Vec<EntityId>,
}

fn add_path(ctx: &mut Ctx, p: AddWireParams, kind: Kind) -> Result<AddWireResult, CoreError> {
    let path = orthogonal_path(&p.points)?;
    ctx.edit(|rec| {
        let sheet = target_sheet(rec, p.sheet)?;
        let d = draw(rec, &sheet, kind, &path)?;
        Ok(AddWireResult {
            ids: d.ids,
            junctions: d.junctions,
        })
    })
}

fn sch_add_wire(ctx: &mut Ctx, p: AddWireParams) -> Result<AddWireResult, CoreError> {
    add_path(ctx, p, Kind::Wire)
}

fn sch_add_bus(ctx: &mut Ctx, p: AddWireParams) -> Result<AddWireResult, CoreError> {
    add_path(ctx, p, Kind::Bus)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Added {
    pub id: EntityId,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntryDirection {
    UpRight,
    DownRight,
    UpLeft,
    DownLeft,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddBusEntryParams {
    #[serde(default)]
    pub sheet: Option<EntityId>,
    /// The end on the bus, `[x, y]` mm.
    pub at: Pt,
    /// Where the other (wire) end goes, 2.54 mm away diagonally.
    pub direction: EntryDirection,
}

fn sch_add_bus_entry(ctx: &mut Ctx, p: AddBusEntryParams) -> Result<Added, CoreError> {
    let s = mm(2.54);
    let size = match p.direction {
        EntryDirection::UpRight => Pt::new(s, -s),
        EntryDirection::DownRight => Pt::new(s, s),
        EntryDirection::UpLeft => Pt::new(-s, -s),
        EntryDirection::DownLeft => Pt::new(-s, s),
    };
    ctx.edit(|rec| {
        let sheet = target_sheet(rec, p.sheet)?;
        let id = rec.insert(Entity::BusEntry(BusEntry {
            sheet,
            at: p.at,
            size,
        }));
        Ok(Added { id })
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PointParams {
    #[serde(default)]
    pub sheet: Option<EntityId>,
    /// `[x, y]` mm.
    pub at: Pt,
}

fn sch_add_junction(ctx: &mut Ctx, p: PointParams) -> Result<Added, CoreError> {
    ctx.edit(|rec| {
        let sheet = target_sheet(rec, p.sheet)?;
        if junction_at(rec.doc(), &sheet, p.at) {
            return Err(invalid("there is a junction here already"));
        }
        let id = rec.insert(Entity::Junction(Junction { sheet, at: p.at }));
        Ok(Added { id })
    })
}

fn sch_add_no_connect(ctx: &mut Ctx, p: PointParams) -> Result<Added, CoreError> {
    ctx.edit(|rec| {
        let sheet = target_sheet(rec, p.sheet)?;
        let taken = rec
            .doc()
            .entities
            .values()
            .any(|e| matches!(e, Entity::NoConnect(n) if n.sheet == sheet && n.at == p.at));
        if taken {
            return Err(invalid("there is a no-connect flag here already"));
        }
        let id = rec.insert(Entity::NoConnect(NoConnect { sheet, at: p.at }));
        Ok(Added { id })
    })
}

fn label_text(text: &str) -> Result<String, CoreError> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > MAX_TEXT_CHARS {
        return Err(invalid(format!(
            "a label has 1–{MAX_TEXT_CHARS} characters"
        )));
    }
    if t.contains(['\n', '\r', '\t']) {
        return Err(invalid("a label is one line"));
    }
    Ok(t.to_string())
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddLabelParams {
    /// `local`: same name on this sheet; `global`: on every sheet;
    /// `hierarchical`: to the pin of this sheet's box on the parent.
    pub kind: LabelKind,
    /// Net name; bus names like `D[0..7]` or `{SDA SCL}` name a bus.
    pub text: String,
    #[serde(default)]
    pub sheet: Option<EntityId>,
    /// Connection point, `[x, y]` mm: put it on a wire or a pin end.
    pub at: Pt,
    /// 0, 90, 180 or 270 degrees.
    #[serde(default)]
    pub rotation: Rot,
    /// Signal direction of global and hierarchical labels.
    #[serde(default)]
    pub shape: LabelShape,
}

fn sch_add_net_label(ctx: &mut Ctx, p: AddLabelParams) -> Result<Added, CoreError> {
    let text = label_text(&p.text)?;
    ctx.edit(|rec| {
        let sheet = target_sheet(rec, p.sheet)?;
        let id = rec.insert(Entity::Label(Label {
            sheet: sheet.clone(),
            kind: p.kind,
            text,
            at: p.at,
            rot: p.rotation,
            shape: p.shape,
        }));
        if p.kind == LabelKind::Hierarchical {
            sync_sheet_pins(rec, &sheet)?;
        }
        Ok(Added { id })
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetLabelParams {
    pub id: EntityId,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub shape: Option<LabelShape>,
}

fn sch_set_label(ctx: &mut Ctx, p: SetLabelParams) -> Result<super::sch::Done, CoreError> {
    let text = p.text.as_deref().map(label_text).transpose()?;
    ctx.edit(|rec| {
        let old = match rec.doc().entities.get(&p.id) {
            Some(Entity::Label(l)) => l.clone(),
            Some(e) => {
                return Err(invalid(format!(
                    "{} is a {}, not a label",
                    p.id.0,
                    e.type_name()
                )));
            }
            None => return Err(not_found(format!("label {} not found", p.id.0))),
        };
        rec.update(&p.id, |e| {
            if let Entity::Label(l) = e {
                if let Some(t) = text.clone() {
                    l.text = t;
                }
                if let Some(s) = p.shape {
                    l.shape = s;
                }
            }
        })?;
        if old.kind == LabelKind::Hierarchical {
            rename_or_reshape_pin(rec, &old, text.as_deref(), p.shape)?;
            sync_sheet_pins(rec, &old.sheet)?;
        }
        Ok(super::sch::Done {})
    })
}

/// Keeps a sheet pin in place when its only label is renamed, and follows
/// a label's new shape.
fn rename_or_reshape_pin(
    rec: &mut Recorder,
    old: &Label,
    text: Option<&str>,
    shape: Option<LabelShape>,
) -> Result<(), CoreError> {
    let Some((box_id, _)) = rec.doc().entities.iter().find_map(|(id, e)| match e {
        Entity::SheetSymbol(b) if b.child == old.sheet => Some((id.clone(), b.clone())),
        _ => None,
    }) else {
        return Ok(());
    };
    let name_left = |doc: &Document, name: &str| {
        doc.entities.values().any(|e| {
            matches!(e, Entity::Label(l) if l.sheet == old.sheet
                && l.kind == LabelKind::Hierarchical && l.text == name)
        })
    };
    let new_name = text.unwrap_or(&old.text).to_string();
    let rename = new_name != old.text && !name_left(rec.doc(), &old.text);
    rec.update(&box_id, |e| {
        let Entity::SheetSymbol(b) = e else { return };
        let target_taken = b.pins.iter().any(|p| p.name == new_name);
        for pin in &mut b.pins {
            if rename && !target_taken && pin.name == old.text {
                pin.name = new_name.clone();
            }
            if let Some(s) = shape
                && pin.name == new_name
            {
                pin.shape = s;
            }
        }
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddTextParams {
    pub text: String,
    #[serde(default)]
    pub sheet: Option<EntityId>,
    /// `[x, y]` mm.
    pub at: Pt,
    #[serde(default)]
    pub rotation: Rot,
    /// Letter height in mm. Default 1.27.
    #[serde(default)]
    pub size: Option<f64>,
}

fn sch_add_text(ctx: &mut Ctx, p: AddTextParams) -> Result<Added, CoreError> {
    if p.text.trim().is_empty() || p.text.chars().count() > 10_000 {
        return Err(invalid("text has 1–10000 characters"));
    }
    let size = p.size.unwrap_or(1.27);
    if !(0.1..=50.0).contains(&size) {
        return Err(invalid("text size is 0.1–50 mm"));
    }
    ctx.edit(|rec| {
        let sheet = target_sheet(rec, p.sheet)?;
        let id = rec.insert(Entity::Text(Text {
            sheet,
            text: p.text,
            at: p.at,
            rot: p.rotation,
            size: mm(size),
        }));
        Ok(Added { id })
    })
}

pub(crate) fn register(r: &mut Registry) {
    use CommandKind::Mutating;
    r.register(TypedCommand::boxed(
        "sch_add_wire",
        Mutating,
        "Draw a wire through `points` (horizontal and vertical steps). Junctions are added where it tees into other wires.",
        sch_add_wire,
    ));
    r.register(TypedCommand::boxed(
        "sch_add_bus",
        Mutating,
        "Draw a bus through `points` (horizontal and vertical steps). Name it with a bus label such as `D[0..7]`.",
        sch_add_bus,
    ));
    r.register(TypedCommand::boxed(
        "sch_add_bus_entry",
        Mutating,
        "Add a 45° entry from a bus to a wire.",
        sch_add_bus_entry,
    ));
    r.register(TypedCommand::boxed(
        "sch_add_junction",
        Mutating,
        "Add a junction dot joining wires that cross or tee.",
        sch_add_junction,
    ));
    r.register(TypedCommand::boxed(
        "sch_add_no_connect",
        Mutating,
        "Mark a pin as intentionally unconnected.",
        sch_add_no_connect,
    ));
    r.register(TypedCommand::boxed(
        "sch_add_net_label",
        Mutating,
        "Name a net with a local, global or hierarchical label at a wire or pin end. A hierarchical label adds a pin to the sheet's box on the parent.",
        sch_add_net_label,
    ));
    r.register(TypedCommand::boxed(
        "sch_set_label",
        Mutating,
        "Rename a net label or change its shape.",
        sch_set_label,
    ));
    r.register(TypedCommand::boxed(
        "sch_add_text",
        Mutating,
        "Add a note (plain text) to a sheet.",
        sch_add_text,
    ));
}
