//! ERC commands.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::NoParams;
use super::sch::{invalid, not_found, require_sheet, settings, store_settings};
use crate::engine::{Ctx, Session, no_project};
use crate::error::CoreError;
use crate::model::EntityId;
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::erc::{
    ErcReport, ErcSettings, Exclusion, Level, PIN_TYPES, RuleId, Violation, check,
};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunParams {
    /// Only findings on this sheet. Omit for the whole schematic.
    #[serde(default)]
    pub sheet: Option<EntityId>,
}

fn run_erc(ctx: &mut Ctx, p: RunParams) -> Result<ErcReport, CoreError> {
    let Session { doc, conn, erc, .. } = &mut *ctx.session;
    let doc = doc.as_ref().ok_or_else(no_project)?;
    if let Some(s) = &p.sheet {
        require_sheet(doc, s)?;
    }
    let report = ErcReport::new(check(doc, conn.get(doc), &settings(doc).erc));
    *erc = Some(report.clone());
    Ok(match p.sheet {
        Some(s) => ErcReport::new(
            report
                .violations
                .into_iter()
                .filter(|v| v.sheet == s)
                .collect(),
        ),
        None => report,
    })
}

fn get_violations(ctx: &mut Ctx, _: NoParams) -> Result<ErcReport, CoreError> {
    ctx.doc()?;
    Ok(ctx
        .session
        .erc
        .clone()
        .unwrap_or_else(|| ErcReport::new(vec![])))
}

fn last(ctx: &Ctx, id: &str) -> Result<Violation, CoreError> {
    ctx.session
        .erc
        .as_ref()
        .and_then(|r| r.violations.iter().find(|v| v.id == id).cloned())
        .ok_or_else(|| {
            not_found(format!(
                "no violation {id} in the last check; run run_erc first"
            ))
        })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdParams {
    /// A violation id from `run_erc`.
    pub id: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Explanation {
    pub what: String,
    pub why: String,
    pub how_to_fix: String,
}

fn explain_violation(ctx: &mut Ctx, p: IdParams) -> Result<Explanation, CoreError> {
    let v = last(ctx, &p.id)?;
    let (why, fix) = v.rule.explain();
    Ok(Explanation {
        what: v.message,
        why: why.into(),
        how_to_fix: fix.into(),
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatrixCell {
    /// Pin type, e.g. `output`.
    pub a: String,
    pub b: String,
    /// `error`, `warning` or `off` (allowed).
    pub level: Level,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetRulesParams {
    /// Rule → `error`, `warning` or `off`.
    #[serde(default)]
    pub levels: Option<BTreeMap<RuleId, Level>>,
    /// Pin type pairs to change (both orders change together).
    #[serde(default)]
    pub matrix: Option<Vec<MatrixCell>>,
}

fn type_index(t: &str) -> Result<usize, CoreError> {
    PIN_TYPES.iter().position(|x| *x == t).ok_or_else(|| {
        invalid(format!(
            "unknown pin type `{t}`; one of: {}",
            PIN_TYPES.join(", ")
        ))
    })
}

fn erc_set_rules(ctx: &mut Ctx, p: SetRulesParams) -> Result<ErcSettings, CoreError> {
    let cells: Vec<(usize, usize, Level)> = p
        .matrix
        .unwrap_or_default()
        .iter()
        .map(|c| Ok((type_index(&c.a)?, type_index(&c.b)?, c.level)))
        .collect::<Result<_, CoreError>>()?;
    ctx.edit(|rec| {
        let mut s = settings(rec.doc());
        for (r, l) in p.levels.unwrap_or_default() {
            s.erc.levels.insert(r, l);
        }
        for (a, b, l) in cells {
            s.erc.matrix.set(a, b, l);
        }
        store_settings(rec, &s)?;
        Ok(s.erc)
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExcludeParams {
    /// A violation id from `run_erc`.
    pub id: String,
    /// Why this is intended.
    #[serde(default)]
    pub comment: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Done {}

fn set_excluded(ctx: &mut Ctx, id: &str, excluded: bool) {
    if let Some(r) = ctx.session.erc.as_mut() {
        for v in &mut r.violations {
            if v.id == id {
                v.excluded = excluded;
            }
        }
        *r = ErcReport::new(std::mem::take(&mut r.violations));
    }
}

fn erc_exclude(ctx: &mut Ctx, p: ExcludeParams) -> Result<Done, CoreError> {
    let v = last(ctx, &p.id)?;
    ctx.edit(|rec| {
        let mut s = settings(rec.doc());
        s.erc.exclusions.retain(|x| x.id != v.id);
        s.erc.exclusions.push(Exclusion {
            id: v.id.clone(),
            rule: v.rule,
            objects: v.objects.clone(),
            comment: p.comment.clone(),
        });
        store_settings(rec, &s)
    })?;
    set_excluded(ctx, &p.id, true);
    Ok(Done {})
}

fn erc_unexclude(ctx: &mut Ctx, p: IdParams) -> Result<Done, CoreError> {
    if !settings(ctx.doc()?)
        .erc
        .exclusions
        .iter()
        .any(|x| x.id == p.id)
    {
        return Err(not_found(format!("violation {} is not excluded", p.id)));
    }
    ctx.edit(|rec| {
        let mut s = settings(rec.doc());
        s.erc.exclusions.retain(|x| x.id != p.id);
        store_settings(rec, &s)
    })?;
    set_excluded(ctx, &p.id, false);
    Ok(Done {})
}

pub(crate) fn register(r: &mut Registry) {
    use CommandKind::{Mutating, Query};
    r.register(TypedCommand::boxed(
        "run_erc",
        Query,
        "Electrical rules check: unconnected pins, pin type conflicts, undriven power, \
         duplicate references, missing footprints, … It checks connections, not \
         whether values are right.",
        run_erc,
    ));
    r.register(TypedCommand::boxed(
        "get_violations",
        Query,
        "Findings of the last run_erc.",
        get_violations,
    ));
    r.register(TypedCommand::boxed(
        "explain_violation",
        Query,
        "What a finding of the last run_erc means, why it matters and how to fix it.",
        explain_violation,
    ));
    r.register(TypedCommand::boxed(
        "erc_set_rules",
        Mutating,
        "Set ERC rule levels (error, warning, off) and pin conflict matrix entries.",
        erc_set_rules,
    ));
    r.register(TypedCommand::boxed(
        "erc_exclude",
        Mutating,
        "Mark a finding as intended, with a comment; it stays listed but no longer counts.",
        erc_exclude,
    ));
    r.register(TypedCommand::boxed(
        "erc_unexclude",
        Mutating,
        "Make an excluded finding count again.",
        erc_unexclude,
    ));
}
