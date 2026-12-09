//! `sch_add_wire`: wires drawn through points.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::sch::{invalid, target_sheet};
use crate::engine::Ctx;
use crate::error::CoreError;
use crate::model::{Entity, EntityId};
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::model::Wire;
use crate::schematic::units::Pt;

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
    /// One wire per segment.
    pub ids: Vec<EntityId>,
}

fn sch_add_wire(ctx: &mut Ctx, p: AddWireParams) -> Result<AddWireResult, CoreError> {
    if p.points.len() < 2 {
        return Err(invalid("a wire needs at least two points"));
    }
    for (i, w) in p.points.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        if a == b {
            return Err(invalid(format!("points {i} and {} are the same", i + 1)));
        }
        if a.x != b.x && a.y != b.y {
            return Err(invalid(format!(
                "points {i} and {} make a diagonal; wires run horizontally or vertically",
                i + 1
            )));
        }
    }
    ctx.edit(|rec| {
        let sheet = target_sheet(rec, p.sheet)?;
        let ids = p
            .points
            .windows(2)
            .map(|w| {
                rec.insert(Entity::Wire(Wire {
                    sheet: sheet.clone(),
                    a: w[0],
                    b: w[1],
                }))
            })
            .collect();
        Ok(AddWireResult { ids })
    })
}

pub(crate) fn register(r: &mut Registry) {
    r.register(TypedCommand::boxed(
        "sch_add_wire",
        CommandKind::Mutating,
        "Draw a wire through `points` (horizontal and vertical steps).",
        sch_add_wire,
    ));
}
