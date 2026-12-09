//! `library_*` commands: thin wrappers over the library service.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Empty, NoParams};
use crate::engine::Ctx;
use crate::error::{CoreError, ErrorCode};
use crate::library::{
    FootprintDetails, JobId, JobStatus, LibraryOverview, MAX_SEARCH_LIMIT, ModelFetch,
    SearchRequest, SearchResponse, SourceId, SymbolDetails,
};
use crate::registry::{CommandKind, Registry, TypedCommand};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstallParams {
    /// Official version such as `10.0.8`. Omit for the version this IDraft ships with.
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddFolderParams {
    /// Absolute path of a folder with KiCad libraries (`.kicad_sym`,
    /// `.kicad_symdir`, `.pretty`), or a KiCad installation's `share/kicad`.
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RefreshParams {
    /// Source to re-index; omit for all.
    #[serde(default)]
    pub source_id: Option<SourceId>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceParams {
    pub source_id: SourceId,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JobParams {
    pub job_id: JobId,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdParams {
    /// `Library:Name`, as returned by `library_search`.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FetchModelParams {
    /// Footprint id, `Library:Name`.
    pub footprint_id: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct JobStarted {
    /// Follow it with `library_job`.
    pub job_id: JobId,
}

fn list(ctx: &mut Ctx, _: NoParams) -> Result<LibraryOverview, CoreError> {
    ctx.library()?.list()
}

fn install_official(ctx: &mut Ctx, p: InstallParams) -> Result<JobStarted, CoreError> {
    let job_id = ctx.library()?.install_official(p.version)?;
    Ok(JobStarted { job_id })
}

fn add_folder(ctx: &mut Ctx, p: AddFolderParams) -> Result<JobStarted, CoreError> {
    if !Path::new(&p.path).is_absolute() {
        return Err(CoreError::new(
            ErrorCode::InvalidParams,
            format!("`{}` is not an absolute path", p.path),
        ));
    }
    let job_id = ctx.library()?.add_folder(PathBuf::from(p.path))?;
    Ok(JobStarted { job_id })
}

fn refresh(ctx: &mut Ctx, p: RefreshParams) -> Result<JobStarted, CoreError> {
    let job_id = ctx.library()?.refresh(p.source_id)?;
    Ok(JobStarted { job_id })
}

fn remove(ctx: &mut Ctx, p: SourceParams) -> Result<Empty, CoreError> {
    ctx.library()?.remove(p.source_id)?;
    Ok(Empty {})
}

fn job(ctx: &mut Ctx, p: JobParams) -> Result<JobStatus, CoreError> {
    ctx.library()?.job(p.job_id)
}

fn search(ctx: &mut Ctx, p: SearchRequest) -> Result<SearchResponse, CoreError> {
    if p.limit.is_some_and(|l| l == 0 || l > MAX_SEARCH_LIMIT) {
        return Err(CoreError::new(
            ErrorCode::InvalidParams,
            format!("limit must be between 1 and {MAX_SEARCH_LIMIT}"),
        ));
    }
    ctx.library()?.search(&p)
}

fn get_symbol(ctx: &mut Ctx, p: IdParams) -> Result<SymbolDetails, CoreError> {
    ctx.library()?.symbol(&p.id)
}

fn get_footprint(ctx: &mut Ctx, p: IdParams) -> Result<FootprintDetails, CoreError> {
    ctx.library()?.footprint(&p.id)
}

fn fetch_model(ctx: &mut Ctx, p: FetchModelParams) -> Result<ModelFetch, CoreError> {
    ctx.library()?.fetch_model(&p.footprint_id)
}

pub(crate) fn register(r: &mut Registry) {
    use CommandKind::{Library, LibraryQuery};
    r.register(TypedCommand::boxed(
        "library_list",
        LibraryQuery,
        "List component library sources (official KiCad, installed KiCad, folders) with their state and part counts, running jobs, and KiCad installations found on this computer.",
        list,
    ));
    r.register(TypedCommand::boxed(
        "library_install_official",
        Library,
        "Download the official KiCad symbol and footprint libraries (about 24 MB) from gitlab.com and index them. Returns a job id; follow it with library_job.",
        install_official,
    ));
    r.register(TypedCommand::boxed(
        "library_add_folder",
        Library,
        "Add a folder with KiCad libraries (.kicad_sym, .kicad_symdir, .pretty) and index it. IDraft only reads KiCad files there. Returns a job id.",
        add_folder,
    ));
    r.register(TypedCommand::boxed(
        "library_refresh",
        Library,
        "Re-index one library source, or all when source_id is omitted. Unchanged folders are skipped. Returns a job id.",
        refresh,
    ));
    r.register(TypedCommand::boxed(
        "library_remove",
        Library,
        "Remove a library source from the index. Files on disk are not touched.",
        remove,
    ));
    r.register(TypedCommand::boxed(
        "library_job",
        LibraryQuery,
        "State of a library job: queued, running (with progress 0–1), done (with counts and skipped files) or failed (with the reason).",
        job,
    ));
    r.register(TypedCommand::boxed(
        "library_search",
        LibraryQuery,
        "Search symbols and footprints. Understands values, packages and part words in English, Russian and Chinese: 'resistor 10k 0603' returns a part = symbol Device:R + footprint Resistor_SMD:R_0603_1608Metric + value 10k. Ids look like Library:Name.",
        search,
    ));
    r.register(TypedCommand::boxed(
        "library_get_symbol",
        LibraryQuery,
        "Full symbol by id (Library:Name): properties, units, pins with numbers, names and types, graphics, and a drawing per unit (millimetres, y down).",
        get_symbol,
    ));
    r.register(TypedCommand::boxed(
        "library_get_footprint",
        LibraryQuery,
        "Full footprint by id (Library:Name): pads with shapes, sizes, drills and layers, graphics, a drawing (millimetres, y down) and whether its 3D model is here or downloadable.",
        get_footprint,
    ));
    r.register(TypedCommand::boxed(
        "library_fetch_model",
        Library,
        "Get a footprint's 3D model: returns its local path when it is already here, otherwise starts a download job.",
        fetch_model,
    ));
}
