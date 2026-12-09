//! `Library`: the index of every library source, shared across threads.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use idraft_core::error::{CoreError, ErrorCode};
use idraft_core::library::{
    JobKind, JobState, JobStatus, SourceId, SourceInfo, SourceKind, SourceState, SymbolDetails,
    UnitView,
};
use idraft_kicad::symbol::Symbol;
use idraft_kicad::view::symbol_view;
use rusqlite::{Connection, OptionalExtension, params};

use crate::db::{self, decompress, sql_error};
use crate::ingest::{FileStamp, Writer, fingerprint, scan_folder};

/// The component library index. Cheap to clone; every clone shares one database.
#[derive(Clone)]
pub struct Library {
    inner: Arc<Inner>,
}

struct Inner {
    data_dir: PathBuf,
    /// `None` when the database lives in memory (the data folder is unusable).
    db_path: Option<PathBuf>,
    /// Reads, and short writes such as adding a source.
    conn: Mutex<Connection>,
}

/// A source row as stored.
pub(crate) struct SourceRow {
    pub id: SourceId,
    pub kind: SourceKind,
    pub label: String,
    pub path: Option<String>,
    pub state: SourceState,
}

impl Library {
    /// Opens (or creates) `data_dir/library.sqlite`. Never fails: a broken
    /// database is set aside as `library.sqlite.broken` and started afresh.
    pub fn open(data_dir: &Path) -> Library {
        let opened = db::open(data_dir);
        Library {
            inner: Arc::new(Inner {
                data_dir: data_dir.to_path_buf(),
                db_path: opened.path,
                conn: Mutex::new(opened.conn),
            }),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.inner.data_dir
    }

    /// The shared connection. A panic in another thread does not lock it out:
    /// SQLite rolled back whatever that thread had not committed.
    pub(crate) fn conn(&self) -> MutexGuard<'_, Connection> {
        self.inner
            .conn
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs a long write on its own connection, so searches keep reading the
    /// committed index meanwhile (WAL). In memory there is only one connection.
    pub(crate) fn with_writer<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        match &self.inner.db_path {
            Some(path) => f(&mut db::connect(path).map_err(sql_error)?),
            None => f(&mut self.conn()),
        }
    }

    /// Adds a folder-like source and returns its id. Adding the same path
    /// again returns the existing source.
    pub fn add_source(
        &self,
        kind: SourceKind,
        path: &Path,
        label: &str,
    ) -> Result<SourceId, CoreError> {
        if !path.is_dir() {
            return Err(CoreError::new(
                ErrorCode::InvalidParams,
                format!("folder not found: {}", path.display()),
            ));
        }
        let path_text = path.to_string_lossy().into_owned();
        let conn = self.conn();
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM sources WHERE path = ?1",
                [&path_text],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql_error)?;
        if let Some(id) = existing {
            return Ok(id as SourceId);
        }
        conn.execute(
            "INSERT INTO sources(kind, label, path, state) VALUES (?1, ?2, ?3, 'ready')",
            params![db::kind_str(kind), label, path_text],
        )
        .map_err(sql_error)?;
        Ok(conn.last_insert_rowid() as SourceId)
    }

    /// Removes a source and every item it brought. Unknown ids are not an error.
    pub fn remove_source(&self, id: SourceId) -> Result<(), CoreError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(sql_error)?;
        let writer = Writer::begin(tx, id, "")?;
        writer.discard_source()
    }

    pub fn list_sources(&self) -> Vec<SourceInfo> {
        self.try_list_sources().unwrap_or_default()
    }

    fn try_list_sources(&self) -> Result<Vec<SourceInfo>, CoreError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT s.id, s.kind, s.label, s.path, s.version, s.state, s.license,
                    (SELECT count(*) FROM symbols WHERE source_id = s.id),
                    (SELECT count(*) FROM footprints WHERE source_id = s.id)
                 FROM sources s ORDER BY s.id",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SourceInfo {
                    id: r.get::<_, i64>(0)? as SourceId,
                    kind: db::kind_from(&r.get::<_, String>(1)?),
                    label: r.get(2)?,
                    path: r.get(3)?,
                    version: r.get(4)?,
                    state: db::state_from(&r.get::<_, String>(5)?),
                    license: r.get(6)?,
                    symbols: r.get::<_, i64>(7)? as u64,
                    footprints: r.get::<_, i64>(8)? as u64,
                    update_available: None,
                })
            })
            .map_err(sql_error)?;
        rows.collect::<Result<_, _>>().map_err(sql_error)
    }

    pub(crate) fn source(&self, id: SourceId) -> Result<SourceRow, CoreError> {
        self.conn()
            .query_row(
                "SELECT id, kind, label, path, state FROM sources WHERE id = ?1",
                [id as i64],
                |r| {
                    Ok(SourceRow {
                        id: r.get::<_, i64>(0)? as SourceId,
                        kind: db::kind_from(&r.get::<_, String>(1)?),
                        label: r.get(2)?,
                        path: r.get(3)?,
                        state: db::state_from(&r.get::<_, String>(4)?),
                    })
                },
            )
            .optional()
            .map_err(sql_error)?
            .ok_or_else(|| CoreError::new(ErrorCode::NotFound, format!("no library source {id}")))
    }

    fn set_state(&self, id: SourceId, state: SourceState) -> Result<(), CoreError> {
        self.conn()
            .execute(
                "UPDATE sources SET state = ?1 WHERE id = ?2",
                params![db::state_str(state), id as i64],
            )
            .map_err(sql_error)?;
        Ok(())
    }

    fn counts(&self, id: SourceId) -> Result<(u64, u64), CoreError> {
        self.conn()
            .query_row(
                "SELECT (SELECT count(*) FROM symbols WHERE source_id = ?1),
                        (SELECT count(*) FROM footprints WHERE source_id = ?1)",
                [id as i64],
                |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
            )
            .map_err(sql_error)
    }

    fn indexed_files(&self, id: SourceId) -> Result<Vec<FileStamp>, CoreError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT path, size, mtime FROM files WHERE source_id = ?1 ORDER BY path")
            .map_err(sql_error)?;
        let rows = stmt
            .query_map([id as i64], |r| {
                Ok(FileStamp {
                    rel: r.get(0)?,
                    size: r.get::<_, i64>(1)? as u64,
                    mtime: r.get(2)?,
                })
            })
            .map_err(sql_error)?;
        let mut out: Vec<FileStamp> = rows.collect::<Result<_, _>>().map_err(sql_error)?;
        out.sort();
        Ok(out)
    }

    /// Indexes a folder source from scratch, replacing its previous items in
    /// one transaction. Blocking; `progress` gets 0.0 … 1.0.
    pub fn ingest_folder(
        &self,
        source: SourceId,
        progress: &dyn Fn(f32),
    ) -> Result<JobStatus, CoreError> {
        let src = self.source(source)?;
        let root = src
            .path
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::InvalidParams,
                    format!(
                        "folder not found: {}",
                        src.path.as_deref().unwrap_or_default()
                    ),
                )
            })?;
        self.ingest(&src, &root, JobKind::AddFolder, progress)
    }

    fn ingest(
        &self,
        src: &SourceRow,
        root: &Path,
        kind: JobKind,
        progress: &dyn Fn(f32),
    ) -> Result<JobStatus, CoreError> {
        let (groups, mut scan_skipped) = scan_folder(root)
            .map_err(|e| CoreError::new(ErrorCode::Io, format!("{}: {e}", root.display())))?;
        let files = fingerprint(&groups);
        let total = files.len().max(1) as f32;
        let (symbols, footprints, mut skipped) = self.with_writer(|conn| {
            let tx = conn.transaction().map_err(sql_error)?;
            let mut writer = Writer::begin(tx, src.id, &src.label)?;
            let mut done = 0usize;
            for group in groups {
                let texts: Vec<(String, Result<String, String>)> = group
                    .files
                    .iter()
                    .map(|(stamp, path)| {
                        (
                            stamp.rel.clone(),
                            fs::read_to_string(path).map_err(|e| e.to_string()),
                        )
                    })
                    .collect();
                done += texts.len();
                match group.kind {
                    crate::ingest::LibKind::Symbols => writer.symbol_library(&group.name, texts)?,
                    crate::ingest::LibKind::Footprints => {
                        writer.footprint_library(&group.name, texts)?
                    }
                }
                progress(done as f32 / total);
            }
            writer.finish(&files)
        })?;
        scan_skipped.append(&mut skipped);
        Ok(JobStatus {
            id: 0,
            kind,
            state: JobState::Done,
            progress: 1.0,
            message: None,
            symbols,
            footprints,
            skipped: scan_skipped,
            error: None,
        })
    }

    /// Re-indexes a folder source if its files changed. A folder that is gone
    /// marks the source `missing` and keeps its items.
    pub fn refresh_source(
        &self,
        source: SourceId,
        progress: &dyn Fn(f32),
    ) -> Result<JobStatus, CoreError> {
        let src = self.source(source)?;
        let root = match (src.kind, src.path.as_deref()) {
            // Official libraries come from archives: nothing on disk to compare.
            (SourceKind::Official, _) | (_, None) => return self.quiet_status(source, "unchanged"),
            (_, Some(path)) => PathBuf::from(path),
        };
        if !root.is_dir() {
            self.set_state(source, SourceState::Missing)?;
            return self.quiet_status(source, "missing");
        }
        let (groups, _) = scan_folder(&root)
            .map_err(|e| CoreError::new(ErrorCode::Io, format!("{}: {e}", root.display())))?;
        if fingerprint(&groups) == self.indexed_files(source)? {
            if src.state != SourceState::Ready {
                self.set_state(source, SourceState::Ready)?;
            }
            return self.quiet_status(source, "unchanged");
        }
        self.ingest(&src, &root, JobKind::Refresh, progress)
    }

    fn quiet_status(&self, source: SourceId, message: &str) -> Result<JobStatus, CoreError> {
        let (symbols, footprints) = self.counts(source)?;
        Ok(JobStatus {
            id: 0,
            kind: JobKind::Refresh,
            state: JobState::Done,
            progress: 1.0,
            message: Some(message.to_string()),
            symbols,
            footprints,
            skipped: Vec::new(),
            error: None,
        })
    }

    /// A symbol with a drawing for each unit and body style.
    pub fn symbol_details(&self, id: &str) -> Result<SymbolDetails, CoreError> {
        let row: Option<(String, Vec<u8>)> = self
            .conn()
            .query_row(
                "SELECT library, data FROM symbols WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(sql_error)?;
        let (library, data) = row.ok_or_else(|| {
            CoreError::new(
                ErrorCode::NotFound,
                format!("no symbol {id} in the libraries"),
            )
        })?;
        let symbol: Symbol = decompress(&data)?;
        let styles: Vec<u32> = if symbol.units.iter().any(|u| u.body_style == 2) {
            vec![1, 2]
        } else {
            vec![1]
        };
        let mut views = Vec::new();
        for unit in 1..=symbol.unit_count().max(1) {
            for &body_style in &styles {
                views.push(UnitView {
                    unit,
                    body_style,
                    view: symbol_view(&symbol, unit, body_style),
                });
            }
        }
        Ok(SymbolDetails {
            id: id.to_string(),
            library,
            symbol,
            views,
        })
    }
}
