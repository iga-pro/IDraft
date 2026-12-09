//! Component libraries as seen by commands: the data they exchange and the
//! service that keeps them. The service itself (index, downloads) lives in
//! the `idraft-library` crate; the core knows only this trait.

use std::path::PathBuf;

use idraft_kicad::footprint::Footprint;
use idraft_kicad::symbol::Symbol;
use idraft_kicad::view::View;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::CoreError;

pub type SourceId = u64;
pub type JobId = u64;

/// Largest page `library_search` returns.
pub const MAX_SEARCH_LIMIT: u32 = 200;
/// Page size when `limit` is omitted.
pub const DEFAULT_SEARCH_LIMIT: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// Official KiCad libraries downloaded by IDraft.
    Official,
    /// Libraries of a KiCad installed on this computer.
    KicadInstall,
    /// A folder chosen by the person or an agent.
    Folder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceState {
    Ready,
    Indexing,
    /// The folder is gone; its parts stay searchable until removed.
    Missing,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SourceInfo {
    pub id: SourceId,
    pub kind: SourceKind,
    pub label: String,
    pub path: Option<String>,
    pub version: Option<String>,
    pub symbols: u64,
    pub footprints: u64,
    pub state: SourceState,
    /// Newer official version, when one exists.
    pub update_available: Option<String>,
    /// License text shipped with the library (official KiCad libraries).
    pub license: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    InstallOfficial,
    AddFolder,
    Refresh,
    FetchModel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SkippedFile {
    pub path: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JobStatus {
    pub id: JobId,
    pub kind: JobKind,
    pub state: JobState,
    /// 0.0 … 1.0.
    pub progress: f32,
    pub message: Option<String>,
    pub symbols: u64,
    pub footprints: u64,
    pub skipped: Vec<SkippedFile>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LibraryOverview {
    pub sources: Vec<SourceInfo>,
    /// Queued, running and recently finished jobs.
    pub jobs: Vec<JobStatus>,
    /// Folders of KiCad installations found on this computer.
    pub detected_kicad: Vec<String>,
    /// Folder where downloaded 3D models are kept.
    pub models_dir: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// A symbol with a matching footprint and, when asked, a value.
    Part,
    Symbol,
    Footprint,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchRequest {
    /// Words, values and packages, in English, Russian or Chinese:
    /// `resistor 10k 0603`, `LDO 3.3V`, `ESP32-C3`, `светодиод 0603`.
    pub query: String,
    /// Only parts, only symbols or only footprints.
    #[serde(default)]
    pub kind: Option<ItemKind>,
    /// Only this library (`Device`, `Resistor_SMD`, …).
    #[serde(default)]
    pub library: Option<String>,
    /// Only this package (`0603`, `SOT-23-5`, …).
    #[serde(default)]
    pub package: Option<String>,
    /// Page size: 1–200, default 20.
    #[serde(default)]
    pub limit: Option<u32>,
    /// Results to skip, default 0.
    #[serde(default)]
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchHit {
    pub kind: ItemKind,
    /// `Library:Name`, e.g. `Device:R`.
    pub symbol_id: Option<String>,
    /// `Library:Name`, e.g. `Resistor_SMD:R_0603_1608Metric`.
    pub footprint_id: Option<String>,
    /// Value to put on the part, e.g. `10k`.
    pub value: Option<String>,
    pub title: String,
    pub description: String,
    pub library: String,
    pub package: Option<String>,
    /// Values found in the part's name and description, e.g. `3.3V`, `600mA`.
    pub params: Vec<String>,
}

/// How the query was understood.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ParsedQueryInfo {
    pub category: Option<String>,
    pub value: Option<String>,
    pub package: Option<String>,
    pub text: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchResponse {
    pub hits: Vec<SearchHit>,
    /// Matches before paging.
    pub total: u64,
    pub query: ParsedQueryInfo,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UnitView {
    pub unit: u32,
    pub body_style: u32,
    pub view: View,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SymbolDetails {
    pub id: String,
    pub library: String,
    pub symbol: Symbol,
    /// One drawing per unit and body style.
    pub views: Vec<UnitView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ModelState {
    /// The footprint names no 3D model.
    NoModel,
    /// The model file is on this computer.
    Available { path: String },
    /// The model can be downloaded with `library_fetch_model`.
    Downloadable,
    /// The footprint names a model its library does not have.
    NotInLibrary,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FootprintDetails {
    pub id: String,
    pub library: String,
    pub footprint: Footprint,
    pub view: View,
    pub model: ModelState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ModelFetch {
    /// Local path when the model is already here.
    pub path: Option<String>,
    /// Download job otherwise.
    pub job_id: Option<JobId>,
}

/// The library service. Long work (downloads, indexing) runs as jobs on
/// the service's own thread; these methods return quickly.
pub trait LibraryApi: Send + Sync {
    fn list(&self) -> Result<LibraryOverview, CoreError>;
    fn install_official(&self, version: Option<String>) -> Result<JobId, CoreError>;
    fn add_folder(&self, path: PathBuf) -> Result<JobId, CoreError>;
    fn refresh(&self, source: Option<SourceId>) -> Result<JobId, CoreError>;
    fn remove(&self, source: SourceId) -> Result<(), CoreError>;
    fn job(&self, id: JobId) -> Result<JobStatus, CoreError>;
    fn search(&self, request: &SearchRequest) -> Result<SearchResponse, CoreError>;
    fn symbol(&self, id: &str) -> Result<SymbolDetails, CoreError>;
    fn footprint(&self, id: &str) -> Result<FootprintDetails, CoreError>;
    fn fetch_model(&self, footprint_id: &str) -> Result<ModelFetch, CoreError>;
}
