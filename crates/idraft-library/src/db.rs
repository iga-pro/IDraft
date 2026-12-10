//! `library.sqlite`: schema, opening, and recovery from a broken file.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use idraft_core::error::{CoreError, ErrorCode};
use idraft_core::library::{SourceKind, SourceState};
use rusqlite::Connection;

pub(crate) const DB_FILE: &str = "library.sqlite";
pub(crate) const SCHEMA_VERSION: i32 = 1;

/// How KiCad files are read into the index. Raise it whenever a change to
/// the reader changes what is stored for an item (a new field, a fixed
/// value): sources indexed by another reader are then indexed again, folders
/// from disk and the official libraries by downloading the same version.
pub(crate) const READER_VERSION: &str = "2";

/// The `meta` key holding the reader that indexed `source`.
pub(crate) fn reader_key(source: i64) -> String {
    format!("reader.{source}")
}

const SCHEMA: &str = r#"
CREATE TABLE sources(
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    label TEXT NOT NULL,
    path TEXT,
    version TEXT,
    state TEXT NOT NULL,
    license TEXT,
    indexed_at INTEGER
);
CREATE TABLE files(
    source_id INTEGER NOT NULL,
    path TEXT NOT NULL,
    size INTEGER NOT NULL,
    mtime INTEGER NOT NULL
);
CREATE INDEX files_source ON files(source_id);
CREATE TABLE symbols(
    id TEXT PRIMARY KEY,
    source_id INTEGER NOT NULL,
    library TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    keywords TEXT NOT NULL,
    fp_filters TEXT NOT NULL,
    footprint TEXT,
    datasheet TEXT,
    pins INTEGER NOT NULL,
    units INTEGER NOT NULL,
    power INTEGER NOT NULL,
    package TEXT,
    data BLOB NOT NULL
);
CREATE INDEX symbols_source ON symbols(source_id);
CREATE INDEX symbols_name ON symbols(name COLLATE NOCASE);
CREATE TABLE footprints(
    id TEXT PRIMARY KEY,
    source_id INTEGER NOT NULL,
    library TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    tags TEXT NOT NULL,
    pads INTEGER NOT NULL,
    smd INTEGER NOT NULL,
    package TEXT,
    model TEXT,
    data BLOB NOT NULL
);
CREATE INDEX footprints_source ON footprints(source_id);
CREATE INDEX footprints_name ON footprints(name COLLATE NOCASE);
CREATE INDEX footprints_package ON footprints(package);
CREATE TABLE params(
    item_id TEXT NOT NULL,
    unit TEXT NOT NULL,
    value REAL NOT NULL
);
CREATE INDEX params_item ON params(item_id);
CREATE VIRTUAL TABLE items_fts USING fts5(
    id UNINDEXED,
    kind UNINDEXED,
    name,
    library,
    description,
    keywords,
    tokenize = "unicode61 separators '_-.'",
    prefix = '2 3'
);
CREATE TABLE meta(
    key TEXT PRIMARY KEY,
    value TEXT
);
"#;

/// Opens a connection with the settings every connection uses.
pub(crate) fn connect(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    configure(&conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(Duration::from_secs(30))?;
    // WAL lets searches read the old index while a job writes the new one.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(())
}

/// Brings an empty database to the current schema; refuses unknown ones.
fn migrate(conn: &mut Connection) -> Result<(), String> {
    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    match version {
        0 => {
            let tx = conn.transaction().map_err(|e| e.to_string())?;
            tx.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)
                .map_err(|e| e.to_string())?;
            tx.commit().map_err(|e| e.to_string())
        }
        SCHEMA_VERSION => Ok(()),
        other => Err(format!("unknown library database version {other}")),
    }
}

/// The open database: a file in `dir`, or (if the folder is unusable) memory.
pub(crate) struct Opened {
    pub conn: Connection,
    pub path: Option<PathBuf>,
}

/// Opens `dir/library.sqlite`. A file that is not a database, or comes from
/// an unknown schema, is renamed `library.sqlite.broken` and started afresh.
pub(crate) fn open(dir: &Path) -> Opened {
    let path = dir.join(DB_FILE);
    if fs::create_dir_all(dir).is_ok() {
        match try_open(&path) {
            Ok(conn) => {
                return Opened {
                    conn,
                    path: Some(path),
                };
            }
            Err(err) => {
                eprintln!(
                    "idraft: library database {}: {err}; starting a new one",
                    path.display()
                );
                set_aside(&path);
                if let Ok(conn) = try_open(&path) {
                    return Opened {
                        conn,
                        path: Some(path),
                    };
                }
            }
        }
    }
    let mut conn = Connection::open_in_memory().expect("in-memory SQLite");
    migrate(&mut conn).expect("schema in memory");
    Opened { conn, path: None }
}

fn try_open(path: &Path) -> Result<Connection, String> {
    let mut conn = connect(path).map_err(|e| e.to_string())?;
    migrate(&mut conn)?;
    Ok(conn)
}

fn set_aside(path: &Path) {
    let mut broken = path.as_os_str().to_owned();
    broken.push(".broken");
    let _ = fs::remove_file(&broken);
    let _ = fs::rename(path, &broken);
    for suffix in ["-wal", "-shm"] {
        let mut side = path.as_os_str().to_owned();
        side.push(suffix);
        let _ = fs::remove_file(side);
    }
}

pub(crate) fn compress<T: serde::Serialize>(value: &T) -> Vec<u8> {
    let json = serde_json::to_vec(value).expect("library items serialize");
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&json).expect("write to memory");
    enc.finish().expect("write to memory")
}

pub(crate) fn decompress<T: serde::de::DeserializeOwned>(data: &[u8]) -> Result<T, CoreError> {
    let mut json = Vec::new();
    ZlibDecoder::new(data)
        .read_to_end(&mut json)
        .map_err(|e| io_error(format!("library item is damaged: {e}")))?;
    serde_json::from_slice(&json).map_err(|e| io_error(format!("library item is damaged: {e}")))
}

pub(crate) fn io_error(message: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::Io, message)
}

pub(crate) fn sql_error(e: rusqlite::Error) -> CoreError {
    io_error(format!("library database: {e}"))
}

pub(crate) fn kind_str(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Official => "official",
        SourceKind::KicadInstall => "kicad_install",
        SourceKind::Folder => "folder",
    }
}

pub(crate) fn kind_from(s: &str) -> SourceKind {
    match s {
        "official" => SourceKind::Official,
        "kicad_install" => SourceKind::KicadInstall,
        _ => SourceKind::Folder,
    }
}

pub(crate) fn state_str(state: SourceState) -> &'static str {
    match state {
        SourceState::Ready => "ready",
        SourceState::Indexing => "indexing",
        SourceState::Missing => "missing",
        SourceState::Failed => "failed",
    }
}

pub(crate) fn state_from(s: &str) -> SourceState {
    match s {
        "indexing" => SourceState::Indexing,
        "missing" => SourceState::Missing,
        "failed" => SourceState::Failed,
        _ => SourceState::Ready,
    }
}
