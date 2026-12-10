//! Scanning library folders and writing parsed libraries into the index.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use idraft_core::error::{CoreError, ErrorCode};
use idraft_core::library::{SkippedFile, SourceId};
use idraft_kicad::footprint::{Footprint, parse_footprint_file};
use idraft_kicad::symbol::{Symbol, parse_symbol_file, resolve_extends};
use rusqlite::{OptionalExtension, Transaction, params};

use crate::db::{READER_VERSION, compress, reader_key, sql_error};
use crate::params::{package_of, params_from_text};

/// How deep a folder scan goes; guards against symlink loops.
const MAX_DEPTH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LibKind {
    Symbols,
    Footprints,
}

/// One file of a library, as found on disk (or in an archive).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FileStamp {
    /// Relative to the source root, `/`-separated.
    pub rel: String,
    pub size: u64,
    pub mtime: i64,
}

/// One library: a `.kicad_sym` file, a `.kicad_symdir` or a `.pretty` folder.
#[derive(Debug)]
pub(crate) struct LibGroup {
    pub kind: LibKind,
    pub name: String,
    pub files: Vec<(FileStamp, PathBuf)>,
}

/// Every library under `root`, sorted by path, plus folders it could not read.
/// `only` limits the scan to these top-level folders (a KiCad install's
/// `symbols` and `footprints`, not its `demos`).
pub(crate) fn scan_folder(
    root: &Path,
    only: Option<&[&str]>,
) -> std::io::Result<(Vec<LibGroup>, Vec<SkippedFile>)> {
    let mut groups = Vec::new();
    let mut skipped = Vec::new();
    // The root itself must be readable; deeper failures are reported per folder.
    fs::read_dir(root)?;
    match only {
        None => walk(root, root, 0, &mut groups, &mut skipped),
        Some(dirs) => {
            for dir in dirs {
                let path = root.join(dir);
                if path.is_dir() {
                    walk(root, &path, 1, &mut groups, &mut skipped);
                }
            }
        }
    }
    groups.sort_by(|a, b| {
        a.files
            .first()
            .map(|f| &f.0.rel)
            .cmp(&b.files.first().map(|f| &f.0.rel))
    });
    Ok((groups, skipped))
}

fn walk(
    root: &Path,
    dir: &Path,
    depth: usize,
    groups: &mut Vec<LibGroup>,
    skipped: &mut Vec<SkippedFile>,
) {
    let entries = match read_sorted(dir) {
        Ok(e) => e,
        Err(e) => {
            skipped.push(SkippedFile {
                path: rel_of(root, dir),
                error: e.to_string(),
            });
            return;
        }
    };
    for path in entries {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            if let Some(stem) = name.strip_suffix(".kicad_symdir") {
                push_group(
                    root,
                    &path,
                    LibKind::Symbols,
                    stem,
                    "kicad_sym",
                    groups,
                    skipped,
                );
            } else if let Some(stem) = name.strip_suffix(".pretty") {
                push_group(
                    root,
                    &path,
                    LibKind::Footprints,
                    stem,
                    "kicad_mod",
                    groups,
                    skipped,
                );
            } else if !name.ends_with(".3dshapes") && depth < MAX_DEPTH {
                walk(root, &path, depth + 1, groups, skipped);
            }
        } else if let Some(stem) = name.strip_suffix(".kicad_sym")
            && let Some(stamp) = stamp(root, &path)
        {
            groups.push(LibGroup {
                kind: LibKind::Symbols,
                name: stem.to_string(),
                files: vec![(stamp, path.clone())],
            });
        }
    }
}

fn push_group(
    root: &Path,
    dir: &Path,
    kind: LibKind,
    name: &str,
    ext: &str,
    groups: &mut Vec<LibGroup>,
    skipped: &mut Vec<SkippedFile>,
) {
    let entries = match read_sorted(dir) {
        Ok(e) => e,
        Err(e) => {
            skipped.push(SkippedFile {
                path: rel_of(root, dir),
                error: e.to_string(),
            });
            return;
        }
    };
    let files: Vec<_> = entries
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == ext) && p.is_file())
        .filter_map(|p| stamp(root, &p).map(|s| (s, p)))
        .collect();
    if !files.is_empty() {
        groups.push(LibGroup {
            kind,
            name: name.to_string(),
            files,
        });
    }
}

fn read_sorted(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    out.sort();
    Ok(out)
}

fn rel_of(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn stamp(root: &Path, path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0);
    Some(FileStamp {
        rel: rel_of(root, path),
        size: meta.len(),
        mtime,
    })
}

/// The file list a source was indexed from; equal lists mean nothing changed.
pub(crate) fn fingerprint(groups: &[LibGroup]) -> Vec<FileStamp> {
    let mut out: Vec<FileStamp> = groups
        .iter()
        .flat_map(|g| g.files.iter().map(|f| f.0.clone()))
        .collect();
    out.sort();
    out
}

/// Writes one source's libraries inside a single transaction: the old rows
/// are deleted first, and nothing is visible to readers until `finish`.
pub(crate) struct Writer<'c> {
    tx: Transaction<'c>,
    source: SourceId,
    label: String,
    taken_symbols: HashSet<String>,
    taken_footprints: HashSet<String>,
    pub symbols: u64,
    pub footprints: u64,
    pub skipped: Vec<SkippedFile>,
}

impl<'c> Writer<'c> {
    pub(crate) fn begin(
        tx: Transaction<'c>,
        source: SourceId,
        label: &str,
    ) -> Result<Self, CoreError> {
        // The source may have been removed while this job waited its turn.
        let exists: Option<i64> = tx
            .query_row(
                "SELECT id FROM sources WHERE id = ?1",
                [source as i64],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql_error)?;
        if exists.is_none() {
            return Err(CoreError::new(
                ErrorCode::NotFound,
                format!("library source {source} was removed"),
            ));
        }
        delete_source_items(&tx, source)?;
        let taken_symbols = libraries(&tx, "symbols")?;
        let taken_footprints = libraries(&tx, "footprints")?;
        Ok(Self {
            tx,
            source,
            label: label.replace(':', "_"),
            taken_symbols,
            taken_footprints,
            symbols: 0,
            footprints: 0,
            skipped: Vec::new(),
        })
    }

    /// A library name not used by another source: `Device`, else `Device (label)`.
    fn library_name(&mut self, kind: LibKind, name: &str) -> String {
        let taken = match kind {
            LibKind::Symbols => &mut self.taken_symbols,
            LibKind::Footprints => &mut self.taken_footprints,
        };
        let name = name.replace(':', "_");
        let mut candidate = name.clone();
        let mut n = 1;
        while taken.contains(&candidate) {
            n += 1;
            candidate = if n == 2 {
                format!("{name} ({})", self.label)
            } else {
                format!("{name} ({} {n})", self.label)
            };
        }
        taken.insert(candidate.clone());
        candidate
    }

    /// Parses and stores a symbol library from its files' texts.
    pub(crate) fn symbol_library(
        &mut self,
        name: &str,
        files: Vec<(String, Result<String, String>)>,
    ) -> Result<(), CoreError> {
        let library = self.library_name(LibKind::Symbols, name);
        let mut symbols: Vec<(String, Symbol)> = Vec::new();
        for (rel, text) in files {
            match text.and_then(|t| parse_symbol_file(&t).map_err(|e| e.to_string())) {
                Ok(file) => symbols.extend(file.symbols.into_iter().map(|s| (rel.clone(), s))),
                Err(error) => self.skipped.push(SkippedFile { path: rel, error }),
            }
        }
        let mut resolved: Vec<Symbol> = symbols.iter().map(|(_, s)| s.clone()).collect();
        let missing: HashSet<String> = resolve_extends(&mut resolved).into_iter().collect();
        let mut seen = HashSet::new();
        for ((rel, original), symbol) in symbols.iter().zip(resolved) {
            if missing.contains(&symbol.name) {
                self.skipped.push(SkippedFile {
                    path: rel.clone(),
                    error: format!(
                        "symbol \"{}\" extends \"{}\", which is not in the library",
                        symbol.name,
                        original.extends.as_deref().unwrap_or_default()
                    ),
                });
                continue;
            }
            if !seen.insert(symbol.name.clone()) {
                self.skipped.push(SkippedFile {
                    path: rel.clone(),
                    error: format!(
                        "symbol \"{}\" is defined twice in library {library}",
                        symbol.name
                    ),
                });
                continue;
            }
            self.insert_symbol(&library, &symbol)?;
        }
        Ok(())
    }

    fn insert_symbol(&mut self, library: &str, s: &Symbol) -> Result<(), CoreError> {
        let id = format!("{library}:{}", s.name);
        let prop = |k: &str| s.property(k).unwrap_or_default().trim().to_string();
        let description = match prop("Description") {
            d if d.is_empty() => prop("ki_description"),
            d => d,
        };
        let keywords = prop("ki_keywords");
        let fp_filters = prop("ki_fp_filters");
        let footprint = Some(prop("Footprint")).filter(|f| !f.is_empty());
        let datasheet = Some(prop("Datasheet")).filter(|d| !d.is_empty() && d != "~");
        let pins: HashSet<&str> = s.pins().map(|p| p.number.as_str()).collect();
        let package = footprint
            .as_deref()
            .and_then(|f| package_of(f.rsplit(':').next().unwrap_or(f)))
            .or_else(|| package_of(&s.name));
        self.tx
            .execute(
                "INSERT INTO symbols(id, source_id, library, name, description, keywords, fp_filters,
                    footprint, datasheet, pins, units, power, package, data)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    id,
                    self.source as i64,
                    library,
                    s.name,
                    description,
                    keywords,
                    fp_filters,
                    footprint,
                    datasheet,
                    pins.len() as i64,
                    s.unit_count() as i64,
                    s.power,
                    package,
                    compress(s),
                ],
            )
            .map_err(sql_error)?;
        for (unit, value) in params_from_text(&s.name, &description) {
            self.tx
                .execute(
                    "INSERT INTO params(item_id, unit, value) VALUES (?1, ?2, ?3)",
                    params![id, unit.as_str(), value],
                )
                .map_err(sql_error)?;
        }
        self.tx
            .execute(
                "INSERT INTO items_fts(id, kind, name, library, description, keywords)
                 VALUES (?1, 'symbol', ?2, ?3, ?4, ?5)",
                params![
                    id,
                    s.name,
                    library,
                    description,
                    format!("{keywords} {fp_filters}").trim()
                ],
            )
            .map_err(sql_error)?;
        self.symbols += 1;
        Ok(())
    }

    /// Parses and stores a footprint library, one `.kicad_mod` per file.
    pub(crate) fn footprint_library(
        &mut self,
        name: &str,
        files: Vec<(String, Result<String, String>)>,
    ) -> Result<(), CoreError> {
        let library = self.library_name(LibKind::Footprints, name);
        let mut seen = HashSet::new();
        for (rel, text) in files {
            match text.and_then(|t| parse_footprint_file(&t).map_err(|e| e.to_string())) {
                Ok(file) => {
                    let fp = file.footprint;
                    if !seen.insert(fp.name.clone()) {
                        self.skipped.push(SkippedFile {
                            path: rel,
                            error: format!(
                                "footprint \"{}\" is defined twice in library {library}",
                                fp.name
                            ),
                        });
                        continue;
                    }
                    self.insert_footprint(&library, &fp)?;
                }
                Err(error) => self.skipped.push(SkippedFile { path: rel, error }),
            }
        }
        Ok(())
    }

    fn insert_footprint(&mut self, library: &str, fp: &Footprint) -> Result<(), CoreError> {
        let id = format!("{library}:{}", fp.name);
        let pads: HashSet<&str> = fp
            .pads
            .iter()
            .map(|p| p.number.as_str())
            .filter(|n| !n.is_empty())
            .collect();
        let model = fp.models.iter().find(|m| !m.hidden).map(|m| m.path.clone());
        self.tx
            .execute(
                "INSERT INTO footprints(id, source_id, library, name, description, tags, pads, smd,
                    package, model, data)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    id,
                    self.source as i64,
                    library,
                    fp.name,
                    fp.description,
                    fp.tags,
                    pads.len() as i64,
                    fp.attributes.iter().any(|a| a == "smd"),
                    package_of(&fp.name),
                    model,
                    compress(fp),
                ],
            )
            .map_err(sql_error)?;
        self.tx
            .execute(
                "INSERT INTO items_fts(id, kind, name, library, description, keywords)
                 VALUES (?1, 'footprint', ?2, ?3, ?4, ?5)",
                params![id, fp.name, library, fp.description, fp.tags],
            )
            .map_err(sql_error)?;
        self.footprints += 1;
        Ok(())
    }

    /// Stores the license text shipped with the source.
    pub(crate) fn set_license(&self, license: Option<&str>) -> Result<(), CoreError> {
        self.tx
            .execute(
                "UPDATE sources SET license = ?1 WHERE id = ?2",
                params![license, self.source as i64],
            )
            .map_err(sql_error)?;
        Ok(())
    }

    /// Records the indexed file list and state, then commits everything.
    pub(crate) fn finish(
        self,
        files: &[FileStamp],
    ) -> Result<(u64, u64, Vec<SkippedFile>), CoreError> {
        let id = self.source as i64;
        for f in files {
            self.tx
                .execute(
                    "INSERT INTO files(source_id, path, size, mtime) VALUES (?1, ?2, ?3, ?4)",
                    params![id, f.rel, f.size as i64, f.mtime],
                )
                .map_err(sql_error)?;
        }
        self.tx
            .execute(
                "UPDATE sources SET state = 'ready', indexed_at = strftime('%s', 'now') WHERE id = ?1",
                [id],
            )
            .map_err(sql_error)?;
        self.tx
            .execute(
                "INSERT INTO meta(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![reader_key(id), READER_VERSION],
            )
            .map_err(sql_error)?;
        self.tx.commit().map_err(sql_error)?;
        Ok((self.symbols, self.footprints, self.skipped))
    }
}

/// Deletes every item a source brought (not the source row itself).
pub(crate) fn delete_source_items(tx: &Transaction, source: SourceId) -> Result<(), CoreError> {
    let id = source as i64;
    tx.execute(
        "DELETE FROM items_fts WHERE (kind = 'symbol' AND id IN (SELECT id FROM symbols WHERE source_id = ?1))
            OR (kind = 'footprint' AND id IN (SELECT id FROM footprints WHERE source_id = ?1))",
        [id],
    )
    .map_err(sql_error)?;
    tx.execute(
        "DELETE FROM params WHERE item_id IN (SELECT id FROM symbols WHERE source_id = ?1)",
        [id],
    )
    .map_err(sql_error)?;
    for table in ["symbols", "footprints", "files"] {
        tx.execute(&format!("DELETE FROM {table} WHERE source_id = ?1"), [id])
            .map_err(sql_error)?;
    }
    Ok(())
}

/// Deletes a source with its items.
pub(crate) fn delete_source(tx: &Transaction, source: SourceId) -> Result<(), CoreError> {
    delete_source_items(tx, source)?;
    tx.execute("DELETE FROM sources WHERE id = ?1", [source as i64])
        .map_err(sql_error)?;
    tx.execute(
        "DELETE FROM meta WHERE key = ?1",
        [reader_key(source as i64)],
    )
    .map_err(sql_error)?;
    Ok(())
}

/// Library names already used by other sources (this source's rows are gone).
fn libraries(tx: &Transaction, table: &str) -> Result<HashSet<String>, CoreError> {
    let mut stmt = tx
        .prepare(&format!("SELECT DISTINCT library FROM {table}"))
        .map_err(sql_error)?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(sql_error)?;
    rows.collect::<Result<_, _>>().map_err(sql_error)
}
