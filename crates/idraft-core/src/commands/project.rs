use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Deserialize;

use super::NoParams;
use crate::engine::{Ctx, ProjectInfo, no_project};
use crate::error::{CoreError, ErrorCode};
use crate::history::Origin;
use crate::io;
use crate::model::Document;
use crate::registry::{CommandKind, Registry, TypedCommand};

const MAX_NAME_CHARS: usize = 200;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewParams {
    /// Project name. Defaults to "Untitled".
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenParams {
    /// Path to a `.idraft` file.
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveParams {
    /// Where to save. Omit to save to the project's current file.
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetNameParams {
    /// New name: 1–200 characters after trimming.
    pub name: String,
}

pub(super) fn refuse_if_transaction_open(ctx: &Ctx) -> Result<(), CoreError> {
    if ctx.session.history.transaction_open() {
        return Err(CoreError::new(
            ErrorCode::TransactionOpen,
            "commit or roll back the open transaction first",
        ));
    }
    Ok(())
}

/// An agent cannot answer "save changes?", so it may not throw away the
/// person's unsaved work.
pub(super) fn refuse_agent_discarding_work(ctx: &Ctx) -> Result<(), CoreError> {
    let dirty = ctx.session.doc.is_some() && ctx.session.history.is_dirty();
    if dirty && matches!(ctx.origin(), Origin::Agent { .. }) {
        return Err(CoreError::new(
            ErrorCode::UnsavedChanges,
            "the open project has unsaved changes; save it first with project_save, or ask the person",
        ));
    }
    Ok(())
}

fn project_new(ctx: &mut Ctx, p: NewParams) -> Result<ProjectInfo, CoreError> {
    refuse_if_transaction_open(ctx)?;
    refuse_agent_discarding_work(ctx)?;
    let name = validate_name(p.name.as_deref().unwrap_or("Untitled"))?;
    ctx.session.doc = Some(Document::new(&name));
    ctx.session.path = None;
    ctx.session.history.clear();
    ctx.session.require_info()
}

fn project_open(ctx: &mut Ctx, p: OpenParams) -> Result<ProjectInfo, CoreError> {
    refuse_if_transaction_open(ctx)?;
    refuse_agent_discarding_work(ctx)?;
    let path = PathBuf::from(p.path);
    let doc = io::load(&path)?;
    ctx.session.doc = Some(doc);
    ctx.session.path = Some(path);
    ctx.session.history.clear();
    ctx.session.require_info()
}

fn project_save(ctx: &mut Ctx, p: SaveParams) -> Result<ProjectInfo, CoreError> {
    let doc = ctx.session.doc.as_ref().ok_or_else(no_project)?;
    let path = match (p.path, &ctx.session.path) {
        (Some(path), _) => PathBuf::from(path),
        (None, Some(path)) => path.clone(),
        (None, None) => {
            return Err(CoreError::new(
                ErrorCode::NoPath,
                "the project has no file yet; pass `path`",
            ));
        }
    };
    io::save(doc, &path)?;
    ctx.session.path = Some(path);
    ctx.session.history.mark_saved();
    ctx.session.require_info()
}

fn project_info(ctx: &mut Ctx, _: NoParams) -> Result<ProjectInfo, CoreError> {
    ctx.session.require_info()
}

fn project_set_name(ctx: &mut Ctx, p: SetNameParams) -> Result<ProjectInfo, CoreError> {
    let name = validate_name(&p.name)?;
    ctx.edit(|rec| {
        rec.set_meta(|m| m.name = name);
        Ok(())
    })?;
    ctx.session.require_info()
}

fn validate_name(raw: &str) -> Result<String, CoreError> {
    let name = raw.trim();
    let len = name.chars().count();
    if len == 0 || len > MAX_NAME_CHARS {
        return Err(CoreError::new(
            ErrorCode::InvalidParams,
            format!("project name must be 1–{MAX_NAME_CHARS} characters, got {len}"),
        ));
    }
    Ok(name.to_string())
}

pub(crate) fn register(r: &mut Registry) {
    use CommandKind::*;
    r.register(TypedCommand::boxed(
        "project_new",
        File,
        "Create a new empty project, replacing the open one (unsaved changes are lost).",
        project_new,
    ));
    r.register(TypedCommand::boxed(
        "project_open",
        File,
        "Open a .idraft project file, replacing the open project.",
        project_open,
    ));
    r.register(TypedCommand::boxed(
        "project_save",
        File,
        "Save the project to its file, or to `path` (which becomes the project's file).",
        project_save,
    ));
    r.register(TypedCommand::boxed(
        "project_info",
        Query,
        "Get the open project's id, name, file path, unsaved-changes flag and format version.",
        project_info,
    ));
    r.register(TypedCommand::boxed(
        "project_set_name",
        Mutating,
        "Rename the project. Undoable.",
        project_set_name,
    ));
}
