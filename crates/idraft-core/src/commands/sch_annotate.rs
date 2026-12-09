//! `sch_annotate`: number the parts.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::sch::{set_field, settings};
use crate::engine::Ctx;
use crate::error::CoreError;
use crate::model::{Entity, EntityId};
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::annotate::annotate;
use crate::schematic::model::{AnnotationOrder, SchematicSettings};

#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Only parts whose reference ends in `?`.
    #[default]
    Unannotated,
    /// Every part, from 1 (gaps closed).
    All,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnnotateParams {
    #[serde(default)]
    pub scope: Scope,
    /// `x_then_y` (default) or `y_then_x`. Kept for later placements.
    #[serde(default)]
    pub order: Option<AnnotationOrder>,
    /// Number sheet 1 from 101, sheet 2 from 201, …. Kept for later placements.
    #[serde(default)]
    pub per_sheet_hundreds: Option<bool>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Change {
    pub id: EntityId,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AnnotateResult {
    pub changed: Vec<Change>,
}

fn sch_annotate(ctx: &mut Ctx, p: AnnotateParams) -> Result<AnnotateResult, CoreError> {
    ctx.edit(|rec| {
        let mut s = settings(rec.doc());
        if let Some(o) = p.order {
            s.annotation.order = o;
        }
        if let Some(h) = p.per_sheet_hundreds {
            s.annotation.per_sheet_hundreds = h;
        }
        store_settings(rec, &s)?;
        let renamed = annotate(rec.doc(), matches!(p.scope, Scope::All), &s.annotation);
        for r in &renamed {
            rec.update(&r.id, |e| {
                if let Entity::Symbol(inst) = e {
                    let at = inst.transform.at;
                    set_field(&mut inst.fields, "Reference", r.to.clone(), at);
                }
            })?;
        }
        Ok(AnnotateResult {
            changed: renamed
                .into_iter()
                .map(|r| Change {
                    id: r.id,
                    from: r.from,
                    to: r.to,
                })
                .collect(),
        })
    })
}

/// Saves `s` when it differs from the stored settings.
fn store_settings(
    rec: &mut crate::model::Recorder,
    s: &SchematicSettings,
) -> Result<(), CoreError> {
    let found = rec.doc().entities.iter().find_map(|(id, e)| match e {
        Entity::SchematicSettings(old) => Some((id.clone(), old.clone())),
        _ => None,
    });
    match found {
        Some((_, old)) if old == *s => Ok(()),
        Some((id, _)) => rec.update(&id, |e| *e = Entity::SchematicSettings(s.clone())),
        None => {
            rec.insert(Entity::SchematicSettings(s.clone()));
            Ok(())
        }
    }
}

pub(crate) fn register(r: &mut Registry) {
    r.register(TypedCommand::boxed(
        "sch_annotate",
        CommandKind::Mutating,
        "Number the parts (R1, R2, …): only those still marked `?`, or all of them \
         from 1, sheet by sheet in the chosen order.",
        sch_annotate,
    ));
}
