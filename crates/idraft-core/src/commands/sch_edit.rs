//! `sch_move`, `sch_rotate`, `sch_mirror`, `sch_delete`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;

use super::sch::{Done, delete_sheet_tree, drop_unused_lib_symbols, invalid, not_found, settings};
use super::sch_wire::{hier_label_sheets, sync_sheet_pins};
use crate::engine::Ctx;
use crate::error::CoreError;
use crate::model::{Document, Entity, EntityId, Recorder};
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::geom::{
    WireEnd, attached_wire_ends, compose_mirror, connection_points, growth, justify_growing,
    mirror_about, mirror_direction, readable, rotate_about, snap,
};
use crate::schematic::model::Wire;
use crate::schematic::units::{Mirror, Pt, Rot};

/// Checks that every id is an object drawn on a sheet; drops repeats.
fn sheet_objects(doc: &Document, ids: &[EntityId]) -> Result<Vec<EntityId>, CoreError> {
    let mut out: Vec<EntityId> = Vec::new();
    for id in ids {
        match doc.entities.get(id) {
            None => return Err(not_found(format!("entity {} not found", id.0))),
            Some(e) if e.sheet().is_none() => {
                return Err(invalid(format!(
                    "{} is a {}; only objects on a sheet can be edited this way",
                    id.0,
                    e.type_name()
                )));
            }
            Some(_) => {
                if !out.contains(id) {
                    out.push(id.clone());
                }
            }
        }
    }
    if out.is_empty() {
        return Err(invalid("give at least one id"));
    }
    Ok(out)
}

/// Applies `f` to every point of an entity's geometry and `fr` to its
/// text directions. Sheet boxes keep their orientation: their corners and
/// pins go through `f` and the box is rebuilt from the new corners.
fn map_entity(e: &mut Entity, f: &dyn Fn(Pt) -> Pt, fr: &dyn Fn(Rot) -> Rot) {
    match e {
        Entity::Symbol(s) => {
            s.transform.at = f(s.transform.at);
            for fl in &mut s.fields {
                let grows = growth(fl.justify, fl.rot).map(|d| f(fl.at + d) - f(fl.at));
                fl.at = f(fl.at);
                fl.rot = readable(fr(fl.rot));
                fl.justify = justify_growing(grows, fl.rot);
            }
        }
        Entity::Wire(w) | Entity::Bus(w) => {
            w.a = f(w.a);
            w.b = f(w.b);
        }
        Entity::Junction(j) => j.at = f(j.at),
        Entity::NoConnect(n) => n.at = f(n.at),
        Entity::BusEntry(b) => {
            let end = f(b.at + b.size);
            b.at = f(b.at);
            b.size = end - b.at;
        }
        Entity::Label(l) => {
            l.at = f(l.at);
            l.rot = fr(l.rot);
        }
        Entity::Text(t) => {
            t.at = f(t.at);
            t.rot = readable(fr(t.rot));
        }
        Entity::SheetSymbol(s) => {
            let (a, b) = (f(s.at), f(s.at + s.size));
            let min = Pt::new(a.x.min(b.x), a.y.min(b.y));
            let max = Pt::new(a.x.max(b.x), a.y.max(b.y));
            s.at = min;
            s.size = max - min;
            for p in &mut s.pins {
                p.at = f(p.at);
            }
        }
        _ => {}
    }
}

// ------------------------------------------------------------------- move

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveParams {
    pub ids: Vec<EntityId>,
    /// `[dx, dy]` mm, y down.
    pub delta: Pt,
    /// `true`: move only the objects, leaving wires where they are.
    /// Default `false`: wire ends on the moved objects follow, keeping 90° bends.
    #[serde(default)]
    pub detach: bool,
}

fn is_horizontal(w: &Wire) -> bool {
    w.a.y == w.b.y && w.a.x != w.b.x
}

fn is_vertical(w: &Wire) -> bool {
    w.a.x == w.b.x && w.a.y != w.b.y
}

/// Things other than `except` with a connection point at `p` on `sheet`.
fn others_at(doc: &Document, sheet: &EntityId, p: Pt, except: &EntityId) -> Vec<EntityId> {
    doc.entities
        .iter()
        .filter(|(id, e)| *id != except && e.sheet() == Some(sheet))
        .filter(|(id, _)| connection_points(doc, id).contains(&p))
        .map(|(id, _)| id.clone())
        .collect()
}

fn set_ends(rec: &mut Recorder, id: &EntityId, a: Pt, b: Pt) -> Result<(), CoreError> {
    if a == b {
        rec.remove(id)?;
        return Ok(());
    }
    rec.update(id, |e| {
        if let Entity::Wire(w) = e {
            w.a = a;
            w.b = b;
        }
    })
}

/// Moves wire ends that sat on moved objects. A wire whose both ends move
/// moves whole. A wire moved across its direction takes its far end along
/// and, at that far end, either stretches the one wire turning there or
/// adds a short segment, so every wire stays horizontal or vertical.
/// `ends` are found before the objects move.
fn drag(rec: &mut Recorder, ids: &[EntityId], ends: &[WireEnd], d: Pt) -> Result<(), CoreError> {
    let mut by_wire: BTreeMap<EntityId, (bool, bool)> = BTreeMap::new();
    for e in ends {
        let slot = by_wire.entry(e.wire.clone()).or_default();
        if e.is_a {
            slot.0 = true;
        } else {
            slot.1 = true;
        }
    }
    for (wid, (a_on, b_on)) in &by_wire {
        let Some(Entity::Wire(w)) = rec.doc().entities.get(wid).cloned() else {
            continue;
        };
        if *a_on && *b_on {
            set_ends(rec, wid, w.a + d, w.b + d)?;
            continue;
        }
        let (near, far) = if *a_on { (w.a, w.b) } else { (w.b, w.a) };
        let across = if is_horizontal(&w) {
            Pt::new(0, d.y)
        } else if is_vertical(&w) {
            Pt::new(d.x, 0)
        } else {
            Pt::default()
        };
        let near2 = near + d;
        if across == Pt::default() {
            let (a, b) = if *a_on { (near2, far) } else { (far, near2) };
            set_ends(rec, wid, a, b)?;
            continue;
        }
        let far2 = far + across;
        let others = others_at(rec.doc(), &w.sheet, far, wid);
        let turning = match others.as_slice() {
            [only] if !by_wire.contains_key(only) && !ids.contains(only) => {
                match rec.doc().entities.get(only) {
                    Some(Entity::Wire(o)) if is_horizontal(&w) && is_vertical(o) => {
                        Some(only.clone())
                    }
                    Some(Entity::Wire(o)) if is_vertical(&w) && is_horizontal(o) => {
                        Some(only.clone())
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        let (a, b) = if *a_on { (near2, far2) } else { (far2, near2) };
        set_ends(rec, wid, a, b)?;
        match turning {
            Some(oid) => {
                let Some(Entity::Wire(o)) = rec.doc().entities.get(&oid).cloned() else {
                    continue;
                };
                let (oa, ob) = if o.a == far { (far2, o.b) } else { (o.a, far2) };
                set_ends(rec, &oid, oa, ob)?;
            }
            None => {
                rec.insert(Entity::Wire(Wire {
                    sheet: w.sheet.clone(),
                    a: far,
                    b: far2,
                }));
            }
        }
    }
    Ok(())
}

fn sch_move(ctx: &mut Ctx, p: MoveParams) -> Result<Done, CoreError> {
    ctx.edit(|rec| {
        let ids = sheet_objects(rec.doc(), &p.ids)?;
        if p.delta == Pt::default() {
            return Ok(Done {});
        }
        let d = p.delta;
        let ends = if p.detach {
            vec![]
        } else {
            attached_wire_ends(rec.doc(), &ids)
        };
        for id in &ids {
            rec.update(id, |e| map_entity(e, &|q| q + d, &|r| r))?;
        }
        drag(rec, &ids, &ends, d)?;
        Ok(Done {})
    })
}

// -------------------------------------------------------- rotate / mirror

/// Points that place an entity, for finding the selection's centre.
fn anchors(e: &Entity) -> Vec<Pt> {
    match e {
        Entity::Symbol(s) => vec![s.transform.at],
        Entity::Wire(w) | Entity::Bus(w) => vec![w.a, w.b],
        Entity::Junction(j) => vec![j.at],
        Entity::NoConnect(n) => vec![n.at],
        Entity::BusEntry(b) => vec![b.at, b.at + b.size],
        Entity::Label(l) => vec![l.at],
        Entity::Text(t) => vec![t.at],
        Entity::SheetSymbol(s) => vec![s.at, s.at + s.size],
        _ => vec![],
    }
}

/// The centre of the selection: a single anchor as is, otherwise the
/// middle of the anchors' bounds snapped to the grid.
fn centre(doc: &Document, ids: &[EntityId]) -> Pt {
    let pts: Vec<Pt> = ids
        .iter()
        .flat_map(|id| anchors(&doc.entities[id]))
        .collect();
    if let [one] = pts.as_slice() {
        return *one;
    }
    let (mut lo, mut hi) = (pts[0], pts[0]);
    for q in &pts {
        lo = Pt::new(lo.x.min(q.x), lo.y.min(q.y));
        hi = Pt::new(hi.x.max(q.x), hi.y.max(q.y));
    }
    snap(
        Pt::new((lo.x + hi.x) / 2, (lo.y + hi.y) / 2),
        settings(doc).grid,
    )
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RotateParams {
    pub ids: Vec<EntityId>,
    /// 90, 180 or 270 degrees counter-clockwise, about the selection's centre.
    pub angle: Rot,
}

fn sch_rotate(ctx: &mut Ctx, p: RotateParams) -> Result<Done, CoreError> {
    ctx.edit(|rec| {
        let ids = sheet_objects(rec.doc(), &p.ids)?;
        let c = centre(rec.doc(), &ids);
        let r = p.angle;
        for id in &ids {
            rec.update(id, |e| {
                if let Entity::Symbol(s) = e {
                    s.transform.rot = s.transform.rot.then(r);
                }
                map_entity(e, &|q| rotate_about(q, c, r), &|x| x.then(r));
            })?;
        }
        Ok(Done {})
    })
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    /// Flip up ↔ down.
    X,
    /// Flip left ↔ right.
    Y,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MirrorParams {
    pub ids: Vec<EntityId>,
    pub axis: Axis,
}

fn sch_mirror(ctx: &mut Ctx, p: MirrorParams) -> Result<Done, CoreError> {
    let m = match p.axis {
        Axis::X => Mirror::X,
        Axis::Y => Mirror::Y,
    };
    ctx.edit(|rec| {
        let ids = sheet_objects(rec.doc(), &p.ids)?;
        let c = centre(rec.doc(), &ids);
        for id in &ids {
            rec.update(id, |e| {
                if let Entity::Symbol(s) = e {
                    (s.transform.rot, s.transform.mirror) =
                        compose_mirror(s.transform.rot, s.transform.mirror, m);
                    // Field text is never mirrored, only moved.
                    let f = |q| mirror_about(q, c, m);
                    s.transform.at = f(s.transform.at);
                    for fl in &mut s.fields {
                        let grows = growth(fl.justify, fl.rot).map(|d| m.flip(d));
                        fl.at = f(fl.at);
                        fl.justify = justify_growing(grows, fl.rot);
                    }
                    return;
                }
                map_entity(e, &|q| mirror_about(q, c, m), &|r| mirror_direction(r, m));
            })?;
        }
        Ok(Done {})
    })
}

// ----------------------------------------------------------------- delete

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteParams {
    /// Objects on sheets. A sheet box deletes its sheet with everything on it.
    pub ids: Vec<EntityId>,
}

fn sch_delete(ctx: &mut Ctx, p: DeleteParams) -> Result<Done, CoreError> {
    ctx.edit(|rec| {
        let ids = sheet_objects(rec.doc(), &p.ids)?;
        let hier = hier_label_sheets(rec.doc(), &ids);
        for id in &ids {
            match rec.doc().entities.get(id) {
                None => continue, // went with a deleted sheet
                Some(Entity::SheetSymbol(b)) => {
                    let child = b.child.clone();
                    delete_sheet_tree(rec, &child)?;
                    if rec.doc().entities.contains_key(id) {
                        rec.remove(id)?;
                    }
                }
                Some(_) => {
                    rec.remove(id)?;
                }
            }
        }
        for sheet in hier {
            if rec.doc().entities.contains_key(&sheet) {
                sync_sheet_pins(rec, &sheet)?;
            }
        }
        drop_unused_lib_symbols(rec)?;
        Ok(Done {})
    })
}

pub(crate) fn register(r: &mut Registry) {
    use CommandKind::Mutating;
    r.register(TypedCommand::boxed(
        "sch_move",
        Mutating,
        "Move objects on a sheet by `delta`. Wire ends on them follow, keeping 90° bends, unless `detach` is true.",
        sch_move,
    ));
    r.register(TypedCommand::boxed(
        "sch_rotate",
        Mutating,
        "Rotate objects counter-clockwise about the selection's centre (snapped to the grid).",
        sch_rotate,
    ));
    r.register(TypedCommand::boxed(
        "sch_mirror",
        Mutating,
        "Mirror objects about the selection's centre: axis `x` flips up/down, `y` left/right.",
        sch_mirror,
    ));
    r.register(TypedCommand::boxed(
        "sch_delete",
        Mutating,
        "Delete objects from sheets; wires attached to deleted parts stay.",
        sch_delete,
    ));
}
