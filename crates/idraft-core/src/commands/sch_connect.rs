//! `sch_connect`: a wire from pin to pin, or a pair of labels.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::sch::{invalid, not_found, settings};
use super::sch_wire::{Kind, draw};
use crate::engine::{Ctx, Session, no_project};
use crate::error::CoreError;
use crate::model::{Document, Entity, EntityId};
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::connectivity::{Connectivity, natural_cmp};
use crate::schematic::geom::{lib_of, pin_points};
use crate::schematic::model::{Label, LabelKind, LabelShape};
use crate::schematic::route::{Obstacles, part_outline, route_any};
use crate::schematic::units::{Nm, Pt, Rot};

/// A pin: `"R1.2"` (reference and pin number) or `{"id": ..., "pin": "2"}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PinSpec {
    Named(String),
    ById { id: EntityId, pin: String },
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConnectParams {
    pub from: PinSpec,
    pub to: PinSpec,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ConnectResult {
    pub wire_ids: Vec<EntityId>,
    pub junctions: Vec<EntityId>,
    /// When no path was found: the net name of the labels placed instead.
    pub via_labels: Option<String>,
}

/// A resolved pin.
struct PinAt {
    symbol: EntityId,
    sheet: EntityId,
    at: Pt,
    /// Centre of the part's outline (to point labels away from it).
    centre: Pt,
}

fn pin_list(doc: &Document, reference: &str) -> Vec<String> {
    let mut pins: Vec<String> = doc
        .entities
        .values()
        .filter_map(|e| match e {
            Entity::Symbol(s) if s.reference() == reference => lib_of(doc, s),
            _ => None,
        })
        .flat_map(|l| {
            l.symbol
                .units
                .iter()
                .flat_map(|u| u.pins.iter().map(|p| p.number.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    pins.sort_by(|a, b| natural_cmp(a, b));
    pins.dedup();
    pins
}

fn resolve(doc: &Document, spec: &PinSpec) -> Result<PinAt, CoreError> {
    let (candidates, pin, name): (Vec<&EntityId>, &str, String) = match spec {
        PinSpec::Named(s) => {
            let Some((r, p)) = s.rsplit_once('.') else {
                return Err(invalid(format!(
                    "pin `{s}` should be a reference and a pin number, like `R1.2`"
                )));
            };
            let ids: Vec<&EntityId> = doc
                .entities
                .iter()
                .filter_map(|(id, e)| match e {
                    Entity::Symbol(x) if x.reference() == r => Some(id),
                    _ => None,
                })
                .collect();
            if ids.is_empty() {
                return Err(not_found(format!("no part {r} on the schematic")));
            }
            (ids, p, r.to_string())
        }
        PinSpec::ById { id, pin } => match doc.entities.get(id) {
            Some(Entity::Symbol(s)) => (vec![id], pin.as_str(), s.reference().to_string()),
            Some(e) => {
                return Err(invalid(format!(
                    "{} is a {}, not a part",
                    id.0,
                    e.type_name()
                )));
            }
            None => return Err(not_found(format!("part {} not found", id.0))),
        },
    };
    for id in candidates {
        let Some(Entity::Symbol(s)) = doc.entities.get(id) else {
            continue;
        };
        let Some(lib) = lib_of(doc, s) else { continue };
        if let Some((_, at)) = pin_points(s, lib).into_iter().find(|(n, _)| n == pin) {
            let r = part_outline(s, lib);
            return Ok(PinAt {
                symbol: id.clone(),
                sheet: s.sheet.clone(),
                at,
                centre: Pt::new((r.min[0] + r.max[0]) / 2, (r.min[1] + r.max[1]) / 2),
            });
        }
    }
    Err(not_found(format!(
        "{name} has no pin {pin}; its pins: {}",
        pin_list(doc, &name).join(", ")
    )))
}

/// Label direction pointing away from the part.
fn outward(p: &PinAt) -> Rot {
    let (dx, dy) = (p.at.x - p.centre.x, p.at.y - p.centre.y);
    if dx.abs() >= dy.abs() {
        if dx < 0 { Rot::R180 } else { Rot::R0 }
    } else if dy < 0 {
        Rot::R90
    } else {
        Rot::R270
    }
}

/// Labels on the pin's own wires: `(kind, text)`.
fn pin_labels(c: &Connectivity, p: &PinAt) -> Vec<(LabelKind, String)> {
    let Some(net) = c.net_of(&p.sheet, p.at) else {
        return vec![];
    };
    let g = &c.nets()[net.0];
    let mut out = Vec::new();
    for (s, k) in &g.members {
        if *s != p.sheet {
            continue;
        }
        let Some(sub) = c.subnet(s, *k) else { continue };
        if sub
            .pins
            .iter()
            .any(|x| x.symbol == p.symbol && x.at == p.at)
        {
            out.extend(sub.labels.iter().map(|(_, k, t)| (*k, t.clone())));
        }
    }
    out
}

fn free_name(doc: &Document, c: &Connectivity) -> String {
    let taken = |n: &str| {
        doc.entities
            .values()
            .any(|e| matches!(e, Entity::Label(l) if l.text == n))
            || c.nets()
                .iter()
                .any(|g| g.name == n || g.aliases.iter().any(|a| a == n))
    };
    (1..)
        .map(|i| format!("N${i}"))
        .find(|n| !taken(n))
        .expect("a free name")
}

/// What `sch_connect` will do, decided before editing.
enum Plan {
    Wire {
        sheet: EntityId,
        path: Vec<Pt>,
    },
    Labels {
        name: String,
        kind: LabelKind,
        at: Vec<(EntityId, Pt, Rot)>,
    },
}

/// A pin and every grid point of the wires already on it (on its sheet):
/// a new wire may end on any of them.
fn reachable(doc: &Document, c: &Connectivity, p: &PinAt, grid: Nm) -> Vec<Pt> {
    let mut pts = vec![p.at];
    let Some(net) = c.net_of(&p.sheet, p.at) else {
        return pts;
    };
    for (s, k) in &c.nets()[net.0].members {
        if *s != p.sheet {
            continue;
        }
        let Some(sub) = c.subnet(s, *k) else { continue };
        for id in &sub.wires {
            let Some(Entity::Wire(w)) = doc.entities.get(id) else {
                continue;
            };
            let (lo, hi) = (w.a.min(w.b), w.a.max(w.b));
            if lo.y == hi.y && lo.y % grid == 0 {
                let start = lo.x.div_euclid(grid) + i64::from(lo.x.rem_euclid(grid) != 0);
                pts.extend((start..=hi.x.div_euclid(grid)).map(|k| Pt::new(k * grid, lo.y)));
            } else if lo.x == hi.x && lo.x % grid == 0 {
                let (y0, y1) = (lo.y.min(hi.y), lo.y.max(hi.y));
                let start = y0.div_euclid(grid) + i64::from(y0.rem_euclid(grid) != 0);
                pts.extend((start..=y1.div_euclid(grid)).map(|k| Pt::new(lo.x, k * grid)));
            }
        }
    }
    pts.sort();
    pts.dedup();
    pts
}

fn plan(doc: &Document, c: &Connectivity, a: &PinAt, b: &PinAt) -> Plan {
    // Already on one net: nothing to draw.
    if a.sheet == b.sheet
        && let (Some(na), Some(nb)) = (c.net_of(&a.sheet, a.at), c.net_of(&b.sheet, b.at))
        && na == nb
    {
        return Plan::Wire {
            sheet: a.sheet.clone(),
            path: vec![],
        };
    }
    if a.sheet == b.sheet {
        let grid = settings(doc).grid;
        let (from, to) = (reachable(doc, c, a, grid), reachable(doc, c, b, grid));
        if let Some(path) = route_any(&Obstacles::of_sheet(doc, &a.sheet), &from, &to, grid) {
            return Plan::Wire {
                sheet: a.sheet.clone(),
                path,
            };
        }
    }
    let (la, lb) = (pin_labels(c, a), pin_labels(c, b));
    let found = la.iter().chain(&lb).next().cloned();
    let mut kind = if a.sheet == b.sheet {
        LabelKind::Local
    } else {
        LabelKind::Global
    };
    let name = match found {
        Some((k, t)) => {
            if k == LabelKind::Global {
                kind = LabelKind::Global;
            }
            t
        }
        None => free_name(doc, c),
    };
    let at = [(a, &la), (b, &lb)]
        .into_iter()
        .filter(|(_, ls)| !ls.iter().any(|(k, t)| *k == kind && *t == name))
        .map(|(p, _)| (p.sheet.clone(), p.at, outward(p)))
        .collect();
    Plan::Labels { name, kind, at }
}

fn sch_connect(ctx: &mut Ctx, p: ConnectParams) -> Result<ConnectResult, CoreError> {
    let plan = {
        let Session { doc, conn, .. } = &mut *ctx.session;
        let doc = doc.as_ref().ok_or_else(no_project)?;
        let a = resolve(doc, &p.from)?;
        let b = resolve(doc, &p.to)?;
        if a.symbol == b.symbol && a.at == b.at {
            return Err(invalid("`from` and `to` are the same pin"));
        }
        plan(doc, conn.get(doc), &a, &b)
    };
    ctx.edit(|rec| match plan {
        Plan::Wire { sheet, path } => {
            if path.len() < 2 {
                return Ok(ConnectResult {
                    wire_ids: vec![],
                    junctions: vec![],
                    via_labels: None,
                });
            }
            let d = draw(rec, &sheet, Kind::Wire, &path)?;
            Ok(ConnectResult {
                wire_ids: d.ids,
                junctions: d.junctions,
                via_labels: None,
            })
        }
        Plan::Labels { name, kind, at } => {
            for (sheet, at, rot) in at {
                rec.insert(Entity::Label(Label {
                    sheet,
                    kind,
                    text: name.clone(),
                    at,
                    rot,
                    shape: LabelShape::default(),
                }));
            }
            Ok(ConnectResult {
                wire_ids: vec![],
                junctions: vec![],
                via_labels: Some(name),
            })
        }
    })
}

pub(crate) fn register(r: &mut Registry) {
    r.register(TypedCommand::boxed(
        "sch_connect",
        CommandKind::Mutating,
        "Connect two pins (`R1.2`, `U1.3`) with a wire routed around parts; \
         when no path exists, both pins get a label of one net instead.",
        sch_connect,
    ));
}
