//! The engine: owns the open project and executes registered commands.

use std::path::PathBuf;
use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, ErrorCode};
use crate::history::{History, HistorySnapshot, Origin};
use crate::library::LibraryApi;
use crate::model::{Change, Direction, Document, FORMAT_VERSION, Recorder, Target};
use crate::registry::Registry;
use crate::schematic::connectivity::Connectivity;

pub use crate::registry::{Command, CommandInfo, CommandKind};

/// Result of a successful command.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExecOutput {
    pub result: Value,
    /// Everything the command changed, for UI refresh and highlighting.
    pub changed: Vec<Target>,
}

/// Summary of the open project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ProjectInfo {
    pub id: String,
    pub name: String,
    pub path: Option<String>,
    pub dirty: bool,
    pub format_version: u32,
}

/// Everything the UI needs to render the shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineState {
    pub project: Option<ProjectInfo>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub transaction_open: bool,
    /// Who owns the open transaction; everyone else gets `busy`.
    pub transaction_owner: Option<Origin>,
    /// Who made the step that undo / redo would apply to.
    pub undo_origin: Option<Origin>,
    pub redo_origin: Option<Origin>,
}

/// Mutable state shared with commands.
#[derive(Debug, Default)]
pub struct Session {
    pub(crate) doc: Option<Document>,
    pub(crate) path: Option<PathBuf>,
    pub(crate) history: History,
    pub(crate) conn: ConnCache,
    /// The last ERC run (for markers); not part of the document.
    pub(crate) erc: Option<crate::schematic::erc::ErcReport>,
}

/// Schematic connectivity, solved lazily: edits are queued and applied on
/// the next query, so commands that never ask pay nothing.
#[derive(Debug)]
pub(crate) struct ConnCache {
    conn: Connectivity,
    pending: Vec<Target>,
    stale: bool,
}

impl Default for ConnCache {
    fn default() -> Self {
        Self {
            conn: Connectivity::default(),
            pending: Vec::new(),
            stale: true,
        }
    }
}

impl ConnCache {
    /// Queues what an edit changed.
    pub(crate) fn note(&mut self, changed: &[Target]) {
        if self.stale {
            return;
        }
        self.pending.extend_from_slice(changed);
        if self.pending.len() > 50_000 {
            self.reset();
        }
    }

    /// The document was replaced: solve from scratch next time.
    pub(crate) fn reset(&mut self) {
        self.stale = true;
        self.pending.clear();
    }

    pub(crate) fn get(&mut self, doc: &Document) -> &Connectivity {
        if self.stale {
            self.conn = Connectivity::build(doc);
            self.stale = false;
            self.pending.clear();
        } else if !self.pending.is_empty() {
            let pending = std::mem::take(&mut self.pending);
            self.conn.update(doc, &pending);
        }
        &self.conn
    }
}

impl Session {
    pub(crate) fn info(&self) -> Option<ProjectInfo> {
        self.doc.as_ref().map(|d| ProjectInfo {
            id: d.meta.id.clone(),
            name: d.meta.name.clone(),
            path: self.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            dirty: self.history.is_dirty(),
            format_version: FORMAT_VERSION,
        })
    }

    pub(crate) fn require_info(&self) -> Result<ProjectInfo, CoreError> {
        self.info().ok_or_else(no_project)
    }
}

/// [`Session`] as plain data; see [`Engine::export_session`].
#[derive(Serialize, Deserialize)]
struct SessionSnapshot {
    doc: Option<Document>,
    path: Option<PathBuf>,
    history: HistorySnapshot,
}

pub(crate) fn no_project() -> CoreError {
    CoreError::new(ErrorCode::NoProject, "no project is open")
}

/// What a command sees while it runs.
pub struct Ctx<'a> {
    pub(crate) session: &'a mut Session,
    pub(crate) origin: &'a Origin,
    pub(crate) changes: Vec<Change>,
    /// Targets touched by non-recorded operations (undo, redo, rollback).
    pub(crate) touched: Vec<Target>,
    pub(crate) library: Option<&'a Arc<dyn LibraryApi>>,
    pub(crate) viewer: Option<&'a Arc<dyn Viewer>>,
}

impl Ctx<'_> {
    /// The window showing the project, if one is open.
    pub fn viewer(&self) -> Option<&dyn Viewer> {
        self.viewer.map(|v| v.as_ref())
    }

    /// The component library service (`library_unavailable` when this
    /// engine runs without one).
    pub fn library(&self) -> Result<&dyn LibraryApi, CoreError> {
        self.library.map(|l| l.as_ref()).ok_or_else(|| {
            CoreError::new(
                ErrorCode::LibraryUnavailable,
                "component libraries are not available in this mode",
            )
        })
    }

    pub fn origin(&self) -> &Origin {
        self.origin
    }

    pub fn doc(&self) -> Result<&Document, CoreError> {
        self.session.doc.as_ref().ok_or_else(no_project)
    }

    /// Edits the document. Changes are kept only if `f` succeeds.
    pub fn edit<R>(
        &mut self,
        f: impl FnOnce(&mut Recorder) -> Result<R, CoreError>,
    ) -> Result<R, CoreError> {
        let doc = self.session.doc.as_mut().ok_or_else(no_project)?;
        let mut rec = Recorder::new(doc);
        match f(&mut rec) {
            Ok(r) => {
                self.changes.extend(rec.into_changes());
                Ok(r)
            }
            Err(e) => {
                rec.revert()?;
                Err(e)
            }
        }
    }
}

/// Owns the open project and the command registry.
pub struct Engine {
    registry: Registry,
    pub(crate) session: Session,
    /// An agent whose transaction was aborted by someone else; its next
    /// command is refused once with `transaction_aborted`.
    aborted: Option<Origin>,
    library: Option<Arc<dyn LibraryApi>>,
    viewer: Option<Arc<dyn Viewer>>,
}

/// The window that shows the project to a person. Headless runs have none.
pub trait Viewer: Send + Sync {
    /// Highlights `ids` for `seconds`; false when nothing could show it.
    fn highlight(&self, ids: &[crate::model::EntityId], seconds: u32) -> bool;
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// Creates an engine with all built-in commands and no open project.
    pub fn new() -> Self {
        let mut registry = Registry::default();
        crate::commands::register_builtins(&mut registry);
        Self {
            registry,
            session: Session::default(),
            aborted: None,
            library: None,
            viewer: None,
        }
    }

    /// Lets `view_*` commands show things in a window.
    pub fn with_viewer(mut self, viewer: Arc<dyn Viewer>) -> Self {
        self.viewer = Some(viewer);
        self
    }

    /// Gives library commands their service.
    pub fn with_library(mut self, library: Arc<dyn LibraryApi>) -> Self {
        self.library = Some(library);
        self
    }

    pub fn commands(&self) -> Vec<CommandInfo> {
        self.registry.list()
    }

    pub fn execute(
        &mut self,
        id: &str,
        params: Value,
        origin: Origin,
    ) -> Result<ExecOutput, CoreError> {
        let cmd = self.registry.get(id).ok_or_else(|| {
            CoreError::new(ErrorCode::UnknownCommand, format!("unknown command `{id}`"))
        })?;
        let info = cmd.info();
        let library_kind = matches!(info.kind, CommandKind::Library | CommandKind::LibraryQuery);
        if !library_kind && self.aborted.as_ref() == Some(&origin) {
            self.aborted = None;
            return Err(CoreError::new(
                ErrorCode::TransactionAborted,
                "your open transaction was rolled back (aborted by the person or after 5 minutes without requests); start the step again",
            ));
        }
        // The person's window always reads, so it can draw an agent's step
        // as it happens; agents still wait for each other's and the
        // person's steps.
        let window_read = origin == Origin::Human && matches!(info.kind, CommandKind::Query);
        if let Some(owner) = self.session.history.open_origin()
            && *owner != origin
            && !library_kind
            && !window_read
        {
            return Err(busy(owner));
        }
        if matches!(info.kind, CommandKind::Mutating | CommandKind::Query)
            && self.session.doc.is_none()
        {
            return Err(no_project());
        }
        let params = if params.is_null() {
            Value::Object(Default::default())
        } else {
            params
        };
        let mut ctx = Ctx {
            session: &mut self.session,
            origin: &origin,
            changes: Vec::new(),
            touched: Vec::new(),
            library: self.library.as_ref(),
            viewer: self.viewer.as_ref(),
        };
        match cmd.run(&mut ctx, params) {
            Ok(result) => {
                let changes = std::mem::take(&mut ctx.changes);
                let mut changed = ctx.touched;
                changed.extend(changes.iter().map(|c| c.target.clone()));
                dedup(&mut changed);
                if matches!(info.kind, CommandKind::File) {
                    self.session.conn.reset();
                    self.session.erc = None;
                } else {
                    self.session.conn.note(&changed);
                }
                self.session.history.record(info.id, origin, changes);
                Ok(ExecOutput { result, changed })
            }
            Err(err) => {
                let changes = std::mem::take(&mut ctx.changes);
                if let Some(doc) = self.session.doc.as_mut() {
                    for c in changes.iter().rev() {
                        doc.apply(c, Direction::Backward)?;
                    }
                }
                Err(err)
            }
        }
    }

    /// Rolls back the open transaction whoever owns it (the person's
    /// "abort" button, the idle-agent watchdog). Returns what it touched.
    pub fn abort_transaction(&mut self) -> Result<Vec<Target>, CoreError> {
        let owner =
            self.session.history.open_origin().cloned().ok_or_else(|| {
                CoreError::new(ErrorCode::NoTransaction, "no transaction is open")
            })?;
        let doc = self.session.doc.as_mut().ok_or_else(no_project)?;
        let touched = self.session.history.rollback(doc)?;
        self.session.conn.note(&touched);
        if matches!(owner, Origin::Agent { .. }) {
            self.aborted = Some(owner);
        }
        Ok(touched)
    }

    /// The open project with its file path and undo history, as JSON, so
    /// another IDraft process can take over the work (a background IDraft
    /// handing it to the window). An open transaction is rolled back first.
    pub fn export_session(&mut self) -> Value {
        if self.session.history.open_origin().is_some() {
            let _ = self.abort_transaction();
        }
        serde_json::to_value(SessionSnapshot {
            doc: self.session.doc.clone(),
            path: self.session.path.clone(),
            history: self.session.history.snapshot(),
        })
        .expect("a session serializes")
    }

    /// Takes over a session from [`Engine::export_session`]. Refused while a
    /// project is open, so it never replaces anyone's work.
    pub fn import_session(&mut self, snapshot: Value) -> Result<(), CoreError> {
        if self.session.doc.is_some() {
            return Err(CoreError::new(ErrorCode::Busy, "a project is already open"));
        }
        let s: SessionSnapshot = serde_json::from_value(snapshot).map_err(|e| {
            CoreError::new(
                ErrorCode::InvalidParams,
                format!("not an IDraft session: {e}"),
            )
        })?;
        self.session = Session {
            doc: s.doc,
            path: s.path,
            history: History::from_snapshot(s.history),
            conn: ConnCache::default(),
            erc: None,
        };
        Ok(())
    }

    /// The open project's document, read-only.
    pub fn document(&self) -> Option<&Document> {
        self.session.doc.as_ref()
    }

    pub fn state(&self) -> EngineState {
        let h = &self.session.history;
        EngineState {
            project: self.session.info(),
            can_undo: h.can_undo(),
            can_redo: h.can_redo(),
            undo_label: h.undo_label().map(str::to_string),
            redo_label: h.redo_label().map(str::to_string),
            transaction_open: h.transaction_open(),
            transaction_owner: h.open_origin().cloned(),
            undo_origin: h.undo_origin().cloned(),
            redo_origin: h.redo_origin().cloned(),
        }
    }
}

fn busy(owner: &Origin) -> CoreError {
    let who = match owner {
        Origin::Human => "the person".to_string(),
        Origin::Agent { session } => format!("an agent ({session})"),
        Origin::Plugin { id } => format!("the plugin {id}"),
    };
    CoreError::new(
        ErrorCode::Busy,
        format!("{who} is in the middle of a step; try again when it is finished"),
    )
}

fn dedup(targets: &mut Vec<Target>) {
    let mut seen = Vec::with_capacity(targets.len());
    targets.retain(|t| {
        if seen.contains(t) {
            false
        } else {
            seen.push(t.clone());
            true
        }
    });
}
