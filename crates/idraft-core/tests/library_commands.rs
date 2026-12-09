//! Library commands reach the library service through `Ctx::library()`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use idraft_core::engine::{CommandKind, Engine};
use idraft_core::history::Origin;
use idraft_core::library::{
    FootprintDetails, JobId, JobStatus, LibraryApi, LibraryOverview, ModelFetch, SearchRequest,
    SearchResponse, SourceId, SymbolDetails,
};
use idraft_core::{CoreError, ErrorCode};
use serde_json::json;

/// Records which library methods were called; answers with empty values.
#[derive(Default)]
struct Recorder(Mutex<Vec<String>>);

impl Recorder {
    fn log(&self, s: impl Into<String>) {
        self.0.lock().unwrap().push(s.into());
    }
    fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

fn not_found() -> CoreError {
    CoreError::new(ErrorCode::NotFound, "nothing here")
}

impl LibraryApi for Recorder {
    fn list(&self) -> Result<LibraryOverview, CoreError> {
        self.log("list");
        Ok(LibraryOverview::default())
    }
    fn install_official(&self, version: Option<String>) -> Result<JobId, CoreError> {
        self.log(format!("install {version:?}"));
        Ok(1)
    }
    fn add_folder(&self, path: PathBuf) -> Result<JobId, CoreError> {
        self.log(format!("add {}", path.display()));
        Ok(2)
    }
    fn refresh(&self, source: Option<SourceId>) -> Result<JobId, CoreError> {
        self.log(format!("refresh {source:?}"));
        Ok(3)
    }
    fn remove(&self, source: SourceId) -> Result<(), CoreError> {
        self.log(format!("remove {source}"));
        Ok(())
    }
    fn job(&self, id: JobId) -> Result<JobStatus, CoreError> {
        self.log(format!("job {id}"));
        Err(not_found())
    }
    fn search(&self, q: &SearchRequest) -> Result<SearchResponse, CoreError> {
        self.log(format!("search {}", q.query));
        Ok(SearchResponse::default())
    }
    fn symbol(&self, id: &str) -> Result<SymbolDetails, CoreError> {
        self.log(format!("symbol {id}"));
        Err(not_found())
    }
    fn footprint(&self, id: &str) -> Result<FootprintDetails, CoreError> {
        self.log(format!("footprint {id}"));
        Err(not_found())
    }
    fn fetch_model(&self, footprint_id: &str) -> Result<ModelFetch, CoreError> {
        self.log(format!("model {footprint_id}"));
        Ok(ModelFetch {
            path: None,
            job_id: Some(4),
        })
    }
}

fn engine() -> (Engine, Arc<Recorder>) {
    let rec = Arc::new(Recorder::default());
    (Engine::new().with_library(rec.clone()), rec)
}

fn abs(p: &str) -> String {
    std::env::temp_dir().join(p).to_string_lossy().into_owned()
}

#[test]
fn library_commands_work_without_a_project() {
    let (mut e, rec) = engine();
    let ok = |e: &mut Engine, id: &str, p: serde_json::Value| {
        e.execute(id, p, Origin::Human)
            .unwrap_or_else(|err| panic!("{id}: {err}"))
            .result
    };
    ok(&mut e, "library_list", json!({}));
    assert_eq!(
        ok(&mut e, "library_install_official", json!({}))["job_id"],
        1
    );
    assert_eq!(
        ok(&mut e, "library_add_folder", json!({"path": abs("libs")}))["job_id"],
        2
    );
    assert_eq!(
        ok(&mut e, "library_refresh", json!({"source_id": 5}))["job_id"],
        3
    );
    ok(&mut e, "library_remove", json!({"source_id": 5}));
    ok(&mut e, "library_search", json!({"query": "R 10k"}));
    assert_eq!(
        ok(
            &mut e,
            "library_fetch_model",
            json!({"footprint_id": "A:B"})
        )["job_id"],
        4
    );
    let err = e
        .execute(
            "library_get_symbol",
            json!({"id": "Device:R"}),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
    assert_eq!(
        rec.calls(),
        vec![
            "list".to_string(),
            "install None".into(),
            format!("add {}", abs("libs")),
            "refresh Some(5)".into(),
            "remove 5".into(),
            "search R 10k".into(),
            "model A:B".into(),
            "symbol Device:R".into(),
        ]
    );
}

#[test]
fn library_commands_run_while_an_agent_transaction_is_open() {
    let (mut e, _) = engine();
    let agent = Origin::Agent {
        session: "claude-code".into(),
    };
    e.execute("project_new", json!({}), Origin::Human).unwrap();
    e.execute("begin_transaction", json!({"label": "agent step"}), agent)
        .unwrap();
    e.execute("library_search", json!({"query": "LED"}), Origin::Human)
        .expect("searching never waits for someone else's step");
}

#[test]
fn library_commands_leave_history_alone() {
    let (mut e, _) = engine();
    e.execute("project_new", json!({}), Origin::Human).unwrap();
    let before = e.state();
    e.execute("library_install_official", json!({}), Origin::Human)
        .unwrap();
    e.execute("library_search", json!({"query": "x"}), Origin::Human)
        .unwrap();
    let after = e.state();
    assert_eq!(before.undo_label, after.undo_label);
    assert_eq!(before.project.unwrap().dirty, after.project.unwrap().dirty);
}

#[test]
fn without_library_service_commands_say_library_unavailable() {
    let mut e = Engine::new();
    let err = e
        .execute("library_search", json!({"query": "R"}), Origin::Human)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::LibraryUnavailable);
}

#[test]
fn relative_folder_is_invalid_params() {
    let (mut e, rec) = engine();
    let err = e
        .execute(
            "library_add_folder",
            json!({"path": "libs/kicad"}),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
    assert!(rec.calls().is_empty());
}

#[test]
fn search_limit_over_200_is_invalid_params() {
    let (mut e, rec) = engine();
    let err = e
        .execute(
            "library_search",
            json!({"query": "R", "limit": 201}),
            Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
    e.execute(
        "library_search",
        json!({"query": "R", "limit": 200}),
        Origin::Human,
    )
    .unwrap();
    assert_eq!(rec.calls().len(), 1);
}

#[test]
fn kinds_are_library_and_library_query() {
    let cmds = Engine::new().commands();
    let kind = |id: &str| cmds.iter().find(|c| c.id == id).unwrap().kind;
    for id in [
        "library_list",
        "library_job",
        "library_search",
        "library_get_symbol",
        "library_get_footprint",
    ] {
        assert_eq!(kind(id), CommandKind::LibraryQuery, "{id}");
    }
    for id in [
        "library_install_official",
        "library_add_folder",
        "library_refresh",
        "library_remove",
        "library_fetch_model",
    ] {
        assert_eq!(kind(id), CommandKind::Library, "{id}");
    }
}
