//! Read-only schematic queries.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::NoParams;
use super::sch::{PinInfo, invalid, not_found, pin_infos, require_sheet};
use crate::engine::{Ctx, Session, no_project};
use crate::error::CoreError;
use crate::model::{Document, Entity, EntityId};
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::connectivity::Netlist;
use crate::schematic::geom::{attached_wire_ends, lib_of};
use crate::schematic::scene::sheet_scene;
use crate::schematic::units::{Pt, to_mm};
use idraft_render::scene::Scene;

fn sch_get_netlist(ctx: &mut Ctx, _: NoParams) -> Result<Netlist, CoreError> {
    let Session { doc, conn, .. } = &mut *ctx.session;
    let doc = doc.as_ref().ok_or_else(no_project)?;
    Ok(conn.get(doc).netlist(doc))
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneParams {
    pub sheet: EntityId,
    /// Only the chunks of these objects (the sheet's id stands for its frame).
    #[serde(default)]
    pub owners: Option<Vec<EntityId>>,
}

fn sch_scene(ctx: &mut Ctx, p: SceneParams) -> Result<Scene, CoreError> {
    let doc = ctx.doc()?;
    require_sheet(doc, &p.sheet)?;
    Ok(sheet_scene(doc, &p.sheet, p.owners.as_deref()))
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListParams {
    /// Only objects on this sheet. Omit for the whole project.
    #[serde(default)]
    pub sheet: Option<EntityId>,
    /// Only these types: `symbol`, `wire`, `bus`, `junction`, `no_connect`,
    /// `bus_entry`, `label`, `text`, `sheet_symbol`, `sheet`, `lib_symbol`.
    #[serde(default)]
    pub types: Option<Vec<String>>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ListItem {
    pub id: EntityId,
    #[serde(rename = "type")]
    pub kind: String,
    pub sheet: Option<EntityId>,
    /// One line for people and agents, e.g. `R1 10k (Device:R) at (50.8, 50.8)`.
    pub summary: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ListResult {
    pub items: Vec<ListItem>,
}

fn xy(p: Pt) -> String {
    format!("({}, {})", to_mm(p.x), to_mm(p.y))
}

fn summary(doc: &Document, e: &Entity) -> String {
    match e {
        Entity::Sheet(s) => format!("sheet «{}», page {}", s.name, s.page),
        Entity::SheetSymbol(b) => {
            let name = match doc.entities.get(&b.child) {
                Some(Entity::Sheet(s)) => s.name.as_str(),
                _ => "?",
            };
            format!(
                "box of sheet «{name}» at {}, {} pins",
                xy(b.at),
                b.pins.len()
            )
        }
        Entity::LibSymbol(l) => format!("library copy of {}", l.lib_id),
        Entity::Symbol(s) => {
            let lib = lib_of(doc, s).map(|l| l.lib_id.as_str()).unwrap_or("?");
            let value = s.field("Value").unwrap_or_default();
            format!(
                "{} {value} ({lib}) unit {} at {}",
                s.reference(),
                s.unit,
                xy(s.transform.at)
            )
        }
        Entity::Wire(w) => format!("wire {} – {}", xy(w.a), xy(w.b)),
        Entity::Bus(w) => format!("bus {} – {}", xy(w.a), xy(w.b)),
        Entity::Junction(j) => format!("junction at {}", xy(j.at)),
        Entity::NoConnect(n) => format!("no-connect flag at {}", xy(n.at)),
        Entity::BusEntry(b) => format!("bus entry at {}", xy(b.at)),
        Entity::Label(l) => {
            let kind = serde_json::to_value(l.kind).ok();
            let kind = kind.as_ref().and_then(Value::as_str).unwrap_or("?");
            format!("{kind} label {} at {}", l.text, xy(l.at))
        }
        Entity::Text(t) => {
            let short: String = t.text.chars().take(40).collect();
            format!("text «{short}» at {}", xy(t.at))
        }
        Entity::SchematicSettings(_) => "schematic settings".into(),
        #[allow(unreachable_patterns)]
        _ => e.type_name().into(),
    }
}

fn sch_list(ctx: &mut Ctx, p: ListParams) -> Result<ListResult, CoreError> {
    let doc = ctx.doc()?;
    if let Some(s) = &p.sheet {
        require_sheet(doc, s)?;
    }
    let items = doc
        .entities
        .iter()
        .filter(|(_, e)| p.sheet.is_none() || e.sheet() == p.sheet.as_ref())
        .filter(|(_, e)| {
            p.types
                .as_ref()
                .is_none_or(|t| t.iter().any(|x| x == e.type_name()))
        })
        .map(|(id, e)| ListItem {
            id: id.clone(),
            kind: e.type_name().into(),
            sheet: e.sheet().cloned(),
            summary: summary(doc, e),
        })
        .collect();
    Ok(ListResult { items })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetParams {
    pub id: EntityId,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct GetResult {
    pub id: EntityId,
    #[serde(rename = "type")]
    pub kind: String,
    /// The object as stored in the project file.
    pub entity: Value,
    /// For parts: the pins with their connection points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pins: Option<Vec<PinInfo>>,
}

fn sch_get(ctx: &mut Ctx, p: GetParams) -> Result<GetResult, CoreError> {
    let doc = ctx.doc()?;
    let e = doc
        .entities
        .get(&p.id)
        .ok_or_else(|| not_found(format!("entity {} not found", p.id.0)))?;
    let pins = match e {
        Entity::Symbol(s) => lib_of(doc, s).map(|l| pin_infos(s, l)),
        _ => None,
    };
    Ok(GetResult {
        id: p.id.clone(),
        kind: e.type_name().into(),
        entity: serde_json::to_value(e).map_err(|err| invalid(err.to_string()))?,
        pins,
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueryParams {
    pub sheet: EntityId,
    /// Objects under this point, `[x, y]` mm (smallest first).
    #[serde(default)]
    pub at: Option<Pt>,
    /// Objects wholly inside this rectangle, `[[x1, y1], [x2, y2]]` mm.
    #[serde(default)]
    pub rect: Option<[Pt; 2]>,
    /// Objects of this net (name or alias, as `sch_get_netlist` gives them).
    #[serde(default)]
    pub net: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Ids {
    pub ids: Vec<EntityId>,
}

/// How far from an object a point still hits it.
const HIT: i64 = 300_000;

fn sch_query(ctx: &mut Ctx, p: QueryParams) -> Result<Ids, CoreError> {
    let given = [p.at.is_some(), p.rect.is_some(), p.net.is_some()];
    if given.iter().filter(|g| **g).count() != 1 {
        return Err(invalid("give exactly one of `at`, `rect` or `net`"));
    }
    let Session { doc, conn, .. } = &mut *ctx.session;
    let doc = doc.as_ref().ok_or_else(no_project)?;
    require_sheet(doc, &p.sheet)?;
    if let Some(name) = &p.net {
        let c = conn.get(doc);
        let mut ids: Vec<EntityId> = Vec::new();
        let mut found = false;
        for g in c.nets() {
            if g.name != *name && !g.aliases.contains(name) {
                continue;
            }
            found = true;
            for (s, k) in &g.members {
                if *s != p.sheet {
                    continue;
                }
                let Some(sub) = c.subnet(s, *k) else { continue };
                ids.extend(sub.wires.iter().cloned());
                ids.extend(sub.labels.iter().map(|l| l.0.clone()));
                ids.extend(sub.pins.iter().map(|pin| pin.symbol.clone()));
            }
        }
        if !found {
            return Err(not_found(format!("no net named {name}")));
        }
        ids.sort();
        ids.dedup();
        return Ok(Ids { ids });
    }
    let scene = sheet_scene(doc, &p.sheet, None);
    let mut hits: Vec<(i128, EntityId)> = Vec::new();
    for c in &scene.chunks {
        let id = EntityId(c.owner.clone());
        if !doc.entities.contains_key(&id) {
            continue; // the frame
        }
        let b = c.bbox;
        let area = i128::from(b.max[0] - b.min[0]) * i128::from(b.max[1] - b.min[1]);
        let hit = match (p.at, p.rect) {
            (Some(q), _) => {
                let g = b.grown(HIT);
                g.min[0] <= q.x && q.x <= g.max[0] && g.min[1] <= q.y && q.y <= g.max[1]
            }
            (_, Some([a, z])) => {
                let (lo, hi) = (
                    Pt::new(a.x.min(z.x), a.y.min(z.y)),
                    Pt::new(a.x.max(z.x), a.y.max(z.y)),
                );
                lo.x <= b.min[0] && b.max[0] <= hi.x && lo.y <= b.min[1] && b.max[1] <= hi.y
            }
            _ => false,
        };
        if hit {
            hits.push((area, id));
        }
    }
    hits.sort();
    Ok(Ids {
        ids: hits.into_iter().map(|(_, id)| id).collect(),
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttachedParams {
    pub ids: Vec<EntityId>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AttachedEnd {
    pub wire: EntityId,
    /// `a` or `b`.
    pub end: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Attached {
    /// Wire ends that `sch_move` would drag along.
    pub ends: Vec<AttachedEnd>,
}

fn sch_attached_wires(ctx: &mut Ctx, p: AttachedParams) -> Result<Attached, CoreError> {
    let doc = ctx.doc()?;
    if let Some(id) = p.ids.iter().find(|id| !doc.entities.contains_key(id)) {
        return Err(not_found(format!("entity {} not found", id.0)));
    }
    let ends = attached_wire_ends(doc, &p.ids)
        .into_iter()
        .map(|e| AttachedEnd {
            wire: e.wire,
            end: if e.is_a { "a" } else { "b" }.into(),
        })
        .collect();
    Ok(Attached { ends })
}

pub(crate) fn register(r: &mut Registry) {
    use CommandKind::Query;
    r.register(TypedCommand::boxed(
        "sch_get_netlist",
        Query,
        "The schematic's nets (name, aliases, pins, labels) and parts (reference, value, footprint).",
        sch_get_netlist,
    ));
    r.register(TypedCommand::boxed(
        "sch_scene",
        Query,
        "Drawing primitives of a sheet, one chunk per object (for the canvas).",
        sch_scene,
    ));
    r.register(TypedCommand::boxed(
        "sch_list",
        Query,
        "List schematic objects with a one-line summary each, optionally of one sheet or some types.",
        sch_list,
    ));
    r.register(TypedCommand::boxed(
        "sch_get",
        Query,
        "One schematic object in full; parts also list their pins.",
        sch_get,
    ));
    r.register(TypedCommand::boxed(
        "sch_query",
        Query,
        "Objects of a sheet at a point, inside a rectangle, or on a net.",
        sch_query,
    ));
    r.register(TypedCommand::boxed(
        "sch_attached_wires",
        Query,
        "Wire ends attached to the given objects, which move with them.",
        sch_attached_wires,
    ));
}
