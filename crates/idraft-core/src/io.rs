//! Reading and writing `.idraft` project files.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::error::{CoreError, ErrorCode};
use crate::model::{Document, FORMAT_VERSION};

const FORMAT_TAG: &str = "idraft-project";

fn io_err(path: &Path, e: std::io::Error) -> CoreError {
    CoreError::new(ErrorCode::Io, format!("{}: {e}", path.display()))
}

fn invalid(msg: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::InvalidFile, msg)
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
}

/// Writes the document atomically: temp file in the same directory, fsync, rename.
pub fn save(doc: &Document, path: &Path) -> Result<(), CoreError> {
    let value = json!({
        "format": FORMAT_TAG,
        "format_version": FORMAT_VERSION,
        "meta": doc.meta,
        "entities": doc.entities,
    });
    let mut text = serde_json::to_string_pretty(&value).expect("document always serializes");
    text.push('\n');
    let tmp = tmp_path(path);
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        if tmp.is_file() {
            let _ = std::fs::remove_file(&tmp);
        }
        io_err(path, e)
    })
}

/// Reads a project file, migrating older formats to the current one.
pub fn load(path: &Path) -> Result<Document, CoreError> {
    let text = std::fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| invalid(format!("{} is not an IDraft project: {e}", path.display())))?;
    if value.get("format").and_then(Value::as_str) != Some(FORMAT_TAG) {
        return Err(invalid(format!(
            "{} is not an IDraft project",
            path.display()
        )));
    }
    let version = value
        .get("format_version")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid("missing format_version"))?;
    if version > u64::from(FORMAT_VERSION) {
        return Err(CoreError::new(
            ErrorCode::FormatTooNew,
            format!(
                "file format {version} is newer than supported {FORMAT_VERSION}; update IDraft"
            ),
        ));
    }
    let value = migrate(value, version as u32)?;
    let meta = serde_json::from_value(value["meta"].clone())
        .map_err(|e| invalid(format!("bad project metadata: {e}")))?;
    let entities = serde_json::from_value(value["entities"].clone())
        .map_err(|e| invalid(format!("bad project entities: {e}")))?;
    Ok(Document { meta, entities })
}

/// Upgrades a parsed file from format `from` to [`FORMAT_VERSION`].
/// Each future format bump adds one step here.
pub fn migrate(value: Value, from: u32) -> Result<Value, CoreError> {
    match from {
        1 => Ok(value),
        v => Err(invalid(format!("unknown format version {v}"))),
    }
}
