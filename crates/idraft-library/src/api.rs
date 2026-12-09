//! `LibraryApi`: what the commands, the window and MCP see.

use std::path::PathBuf;

use idraft_core::error::{CoreError, ErrorCode};
use idraft_core::library::{
    FootprintDetails, JobId, JobKind, JobStatus, LibraryApi, LibraryOverview, ModelFetch,
    SearchRequest, SearchResponse, SourceId, SourceKind, SourceState, SymbolDetails,
};

use crate::Library;
use crate::detect::kicad_installs;
use crate::jobs::Task;
use crate::official::{KICAD_LIBRARY_VERSION, parse_version};

impl LibraryApi for Library {
    fn list(&self) -> Result<LibraryOverview, CoreError> {
        if self.first_update_check() {
            let lib = self.clone();
            std::thread::spawn(move || lib.check_for_update(false));
        }
        let update = self.update_available();
        let indexing = self.jobs().running_source();
        let sources = self
            .list_sources()
            .into_iter()
            .map(|mut s| {
                if s.kind == SourceKind::Official {
                    s.update_available = update.clone();
                }
                if Some(s.id) == indexing {
                    s.state = SourceState::Indexing;
                }
                s
            })
            .collect();
        Ok(LibraryOverview {
            sources,
            jobs: self.jobs().snapshot(),
            detected_kicad: kicad_installs()
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            models_dir: self.models_dir().to_string_lossy().into_owned(),
        })
    }

    fn install_official(&self, version: Option<String>) -> Result<JobId, CoreError> {
        let version = version.unwrap_or_else(|| KICAD_LIBRARY_VERSION.to_string());
        if parse_version(&version).is_none() {
            return Err(CoreError::new(
                ErrorCode::InvalidParams,
                format!("version must look like {KICAD_LIBRARY_VERSION}, got {version:?}"),
            ));
        }
        Ok(self.enqueue(
            JobKind::InstallOfficial,
            Task::InstallOfficial { version },
            None,
        ))
    }

    fn add_folder(&self, path: PathBuf) -> Result<JobId, CoreError> {
        if !path.is_absolute() || !path.is_dir() {
            return Err(CoreError::new(
                ErrorCode::InvalidParams,
                format!("folder not found: {}", path.display()),
            ));
        }
        let same = |p: &PathBuf| match (p.canonicalize(), path.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => *p == path,
        };
        let (kind, label) = if kicad_installs().iter().any(same) {
            (
                SourceKind::KicadInstall,
                format!("KiCad ({})", path.display()),
            )
        } else {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            (SourceKind::Folder, name)
        };
        let source = self.add_source(kind, &path, &label)?;
        Ok(self.enqueue(JobKind::AddFolder, Task::AddFolder { source }, Some(source)))
    }

    fn refresh(&self, source: Option<SourceId>) -> Result<JobId, CoreError> {
        let sources: Vec<SourceId> = match source {
            Some(id) => vec![self.source(id)?.id],
            None => self.list_sources().into_iter().map(|s| s.id).collect(),
        };
        let running = (sources.len() == 1).then(|| sources[0]);
        Ok(self.enqueue(JobKind::Refresh, Task::Refresh { sources }, running))
    }

    fn remove(&self, source: SourceId) -> Result<(), CoreError> {
        self.remove_source(source)
    }

    fn job(&self, id: JobId) -> Result<JobStatus, CoreError> {
        self.jobs()
            .status(id)
            .ok_or_else(|| CoreError::new(ErrorCode::NotFound, format!("no library job {id}")))
    }

    fn search(&self, request: &SearchRequest) -> Result<SearchResponse, CoreError> {
        Library::search(self, request)
    }

    fn symbol(&self, id: &str) -> Result<SymbolDetails, CoreError> {
        self.symbol_details(id)
    }

    fn footprint(&self, id: &str) -> Result<FootprintDetails, CoreError> {
        self.footprint_details(id)
    }

    fn fetch_model(&self, footprint_id: &str) -> Result<ModelFetch, CoreError> {
        self.fetch_model_of(footprint_id)
    }
}
