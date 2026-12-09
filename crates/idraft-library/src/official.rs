//! The official KiCad libraries: download from GitLab, index straight from
//! the `.tar.gz` archives, check for newer versions.

use std::cell::Cell;
use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::read::GzDecoder;
use idraft_core::error::{CoreError, ErrorCode};
use idraft_core::library::{JobKind, JobState, JobStatus, SourceId};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

use crate::Library;
use crate::db::sql_error;
use crate::ingest::{LibKind, Writer, delete_source};

/// The KiCad library version this build installs by default.
pub const KICAD_LIBRARY_VERSION: &str = "10.0.8";
/// Overrides the download host (`https://gitlab.com`), e.g. for a mirror.
pub const HOST_ENV: &str = "IDRAFT_KICAD_LIBRARY_URL";
const DEFAULT_HOST: &str = "https://gitlab.com";

/// Largest download accepted; the official archives are about 12 MB.
const MAX_DOWNLOAD: u64 = 1 << 30;
/// Largest single file read from an archive.
const MAX_ENTRY: u64 = 64 << 20;
/// How often (seconds) the update check asks GitLab.
const UPDATE_CHECK_EVERY: i64 = 24 * 60 * 60;

pub fn default_host() -> String {
    std::env::var(HOST_ENV)
        .ok()
        .map(|h| h.trim().trim_end_matches('/').to_string())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| DEFAULT_HOST.to_string())
}

pub fn archive_url(host: &str, repo: &str, version: &str) -> String {
    let host = host.trim_end_matches('/');
    format!("{host}/kicad/libraries/{repo}/-/archive/{version}/{repo}-{version}.tar.gz")
}

pub fn model_url(host: &str, version: &str, path: &str) -> String {
    let host = host.trim_end_matches('/');
    format!("{host}/kicad/libraries/kicad-packages3D/-/raw/{version}/{path}")
}

pub fn tags_url(host: &str) -> String {
    let host = host.trim_end_matches('/');
    format!("{host}/api/v4/projects/kicad%2Flibraries%2Fkicad-symbols/repository/tags?per_page=100")
}

/// `10.0.8` → `[10, 0, 8]`; anything else (`10.0.10-rc1`, `latest`) → `None`.
pub(crate) fn parse_version(v: &str) -> Option<[u32; 3]> {
    let mut parts = v.split('.');
    let mut out = [0u32; 3];
    for slot in &mut out {
        let p = parts.next()?;
        if p.is_empty() || p.len() > 6 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = p.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

fn agent() -> ureq::Agent {
    // The OS trust store, as the integrity check does: antivirus HTTPS
    // scanning and corporate proxies install their roots there.
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .user_agent(concat!("IDraft/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// `https://gitlab.com/…` → `gitlab.com`.
fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest)
}

fn network_error(url: &str, e: impl std::fmt::Display) -> CoreError {
    CoreError::new(ErrorCode::Network, format!("{}: {e}", host_of(url)))
}

fn get(url: &str) -> Result<ureq::http::Response<ureq::Body>, CoreError> {
    match agent().get(url).call() {
        Ok(resp) => Ok(resp),
        Err(ureq::Error::StatusCode(code)) => {
            Err(network_error(url, format!("HTTP {code} for {url}")))
        }
        Err(e) => Err(network_error(url, e)),
    }
}

/// Downloads `url` to `dest` through `dest.part`; nothing is left behind on failure.
pub(crate) fn download(url: &str, dest: &Path, progress: &dyn Fn(f32)) -> Result<(), CoreError> {
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    let result = (|| {
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir).map_err(|e| io_error(dir, e))?;
        }
        let mut resp = get(url)?;
        let total = resp.body().content_length().filter(|n| *n > 0);
        let mut reader = resp.body_mut().as_reader();
        let mut file = File::create(&part).map_err(|e| io_error(&part, e))?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut done: u64 = 0;
        loop {
            let n = reader.read(&mut buf).map_err(|e| network_error(url, e))?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > MAX_DOWNLOAD {
                return Err(network_error(url, "the download is larger than 1 GB"));
            }
            file.write_all(&buf[..n]).map_err(|e| io_error(&part, e))?;
            if let Some(total) = total {
                progress(done as f32 / total as f32);
            }
        }
        file.sync_all().map_err(|e| io_error(&part, e))?;
        drop(file);
        fs::rename(&part, dest).map_err(|e| io_error(dest, e))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

fn io_error(path: &Path, e: impl std::fmt::Display) -> CoreError {
    CoreError::new(ErrorCode::Io, format!("{}: {e}", path.display()))
}

/// Counts compressed bytes read, for progress.
struct Counting<R> {
    inner: R,
    count: Rc<Cell<u64>>,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.count.set(self.count.get() + n as u64);
        Ok(n)
    }
}

impl Library {
    /// Downloads and indexes one official version, then deletes the archives.
    pub(crate) fn install_official_now(
        &self,
        version: &str,
        progress: &dyn Fn(f32),
    ) -> Result<JobStatus, CoreError> {
        let tmp = self.data_dir().join("tmp");
        let sym = tmp.join(format!("kicad-symbols-{version}.tar.gz"));
        let fp = tmp.join(format!("kicad-footprints-{version}.tar.gz"));
        let result = (|| {
            download(
                &archive_url(self.host(), "kicad-symbols", version),
                &sym,
                &|p| progress(p * 0.3),
            )?;
            download(
                &archive_url(self.host(), "kicad-footprints", version),
                &fp,
                &|p| progress(0.3 + p * 0.3),
            )?;
            self.ingest_archives(&sym, &fp, version, &|p| progress(0.6 + p * 0.4))
        })();
        let _ = fs::remove_file(&sym);
        let _ = fs::remove_file(&fp);
        let _ = fs::remove_dir(&tmp);
        result
    }

    /// Indexes the official symbol and footprint archives as a new source,
    /// read as a stream without unpacking. Older official sources are
    /// replaced in the same transaction, so they stay until this one is in.
    pub fn ingest_archives(
        &self,
        symbols_tgz: &Path,
        footprints_tgz: &Path,
        version: &str,
        progress: &dyn Fn(f32),
    ) -> Result<JobStatus, CoreError> {
        let total = [symbols_tgz, footprints_tgz]
            .iter()
            .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
            .sum::<u64>()
            .max(1) as f32;
        let label = format!("KiCad {version}");
        let (symbols, footprints, skipped) = self.with_writer(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(sql_error)?;
            let old: Vec<i64> = {
                let mut stmt = tx
                    .prepare("SELECT id FROM sources WHERE kind = 'official'")
                    .map_err(sql_error)?;
                let rows = stmt.query_map([], |r| r.get(0)).map_err(sql_error)?;
                rows.collect::<Result<_, _>>().map_err(sql_error)?
            };
            for id in old {
                delete_source(&tx, id as SourceId)?;
            }
            tx.execute(
                "INSERT INTO sources(kind, label, version, state) VALUES ('official', ?1, ?2, 'ready')",
                params![label, version],
            )
            .map_err(sql_error)?;
            let id = tx.last_insert_rowid() as SourceId;
            let mut writer = Writer::begin(tx, id, &label)?;
            let read = Rc::new(Cell::new(0u64));
            let on_entry = || progress(read.get() as f32 / total);
            let license = stream_archive(symbols_tgz, LibKind::Symbols, &mut writer, read.clone(), &on_entry)?;
            stream_archive(footprints_tgz, LibKind::Footprints, &mut writer, read.clone(), &on_entry)?;
            writer.set_license(license.as_deref())?;
            writer.finish(&[])
        })?;
        Ok(JobStatus {
            id: 0,
            kind: JobKind::InstallOfficial,
            state: JobState::Done,
            progress: 1.0,
            message: None,
            symbols,
            footprints,
            skipped,
            error: None,
        })
    }

    /// The newer official version of the same series (`10.0.x`), if any.
    /// Asks GitLab at most once a day unless `force`; failures are silent.
    pub fn check_for_update(&self, force: bool) -> Option<String> {
        let installed = self.official_version()?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let last: i64 = self
            .meta("last_tag_check")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if (force || now - last >= UPDATE_CHECK_EVERY)
            && let Ok(tags) = fetch_tags(self.host())
        {
            let newest = newest_in_series(&installed, &tags);
            self.set_meta("latest_tag", newest.as_deref());
            self.set_meta("last_tag_check", Some(&now.to_string()));
        }
        self.update_available()
    }

    /// The stored newest tag, when it is newer than the installed version.
    pub(crate) fn update_available(&self) -> Option<String> {
        let installed = parse_version(&self.official_version()?)?;
        let latest = self.meta("latest_tag")?;
        (parse_version(&latest)? > installed).then_some(latest)
    }

    fn official_version(&self) -> Option<String> {
        self.conn()
            .query_row(
                "SELECT version FROM sources WHERE kind = 'official' ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    fn meta(&self, key: &str) -> Option<String> {
        self.conn()
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    fn set_meta(&self, key: &str, value: Option<&str>) {
        let conn = self.conn();
        let _ = match value {
            Some(v) => conn.execute(
                "INSERT INTO meta(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, v],
            ),
            None => conn.execute("DELETE FROM meta WHERE key = ?1", [key]),
        };
    }
}

fn fetch_tags(host: &str) -> Result<Vec<String>, CoreError> {
    #[derive(serde::Deserialize)]
    struct Tag {
        name: String,
    }
    let url = tags_url(host);
    let mut resp = get(&url)?;
    let text = resp
        .body_mut()
        .with_config()
        .limit(1 << 20)
        .read_to_string()
        .map_err(|e| network_error(&url, e))?;
    let tags: Vec<Tag> = serde_json::from_str(&text).map_err(|e| network_error(&url, e))?;
    Ok(tags.into_iter().map(|t| t.name).collect())
}

/// The highest stable tag with the installed version's major and minor.
fn newest_in_series(installed: &str, tags: &[String]) -> Option<String> {
    let [major, minor, _] = parse_version(installed)?;
    tags.iter()
        .filter_map(|t| parse_version(t).map(|v| (v, t)))
        .filter(|(v, _)| v[0] == major && v[1] == minor)
        .max_by_key(|(v, _)| *v)
        .map(|(_, t)| t.clone())
}

/// A library's name and its files' texts (or read errors), path first.
type PendingLibrary = (String, Vec<(String, Result<String, String>)>);

/// Reads one archive entry by entry and hands each library to the writer
/// once all its files are read (archives list a library's files together).
/// Returns the text of the top-level `LICENSE.md`.
fn stream_archive(
    path: &Path,
    kind: LibKind,
    writer: &mut Writer,
    read: Rc<Cell<u64>>,
    on_entry: &dyn Fn(),
) -> Result<Option<String>, CoreError> {
    let file = File::open(path).map_err(|e| io_error(path, e))?;
    let counting = Counting {
        inner: BufReader::new(file),
        count: read,
    };
    let mut archive = tar::Archive::new(GzDecoder::new(counting));
    let bad = |e: std::io::Error| {
        CoreError::new(ErrorCode::InvalidFile, format!("{}: {e}", path.display()))
    };
    let mut license = None;
    let mut current: Option<PendingLibrary> = None;
    let flush = |writer: &mut Writer, lib: Option<PendingLibrary>| match lib {
        Some((name, files)) => match kind {
            LibKind::Symbols => writer.symbol_library(&name, files),
            LibKind::Footprints => writer.footprint_library(&name, files),
        },
        None => Ok(()),
    };
    for entry in archive.entries().map_err(bad)? {
        let mut entry = entry.map_err(bad)?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let full = entry
            .path()
            .map_err(bad)?
            .to_string_lossy()
            .replace('\\', "/");
        // Strip the archive's top folder, `kicad-symbols-10.0.8/`.
        let Some((_, rel)) = full.split_once('/') else {
            continue;
        };
        let rel = rel.to_string();
        if rel == "LICENSE.md" {
            let mut text = String::new();
            entry.take(1 << 20).read_to_string(&mut text).map_err(bad)?;
            license = Some(text);
            continue;
        }
        let Some(library) = library_of(&rel, kind) else {
            continue;
        };
        let text = if entry.size() > MAX_ENTRY {
            Err(format!("file is larger than {} MB", MAX_ENTRY >> 20))
        } else {
            let mut text = String::new();
            entry
                .read_to_string(&mut text)
                .map(|_| text)
                .map_err(|e| e.to_string())
        };
        if current.as_ref().is_some_and(|(name, _)| *name != library) {
            flush(writer, current.take())?;
        }
        current
            .get_or_insert_with(|| (library, Vec::new()))
            .1
            .push((rel, text));
        on_entry();
    }
    flush(writer, current.take())?;
    Ok(license)
}

/// The library a file in an archive belongs to: `Device.kicad_symdir/R.kicad_sym`
/// → `Device`; a top-level `Old.kicad_sym` → `Old`; `X.pretty/Y.kicad_mod` → `X`.
fn library_of(rel: &str, kind: LibKind) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    match (kind, parts.as_slice()) {
        (LibKind::Symbols, [dir, file]) if file.ends_with(".kicad_sym") => {
            dir.strip_suffix(".kicad_symdir").map(str::to_string)
        }
        (LibKind::Symbols, [file]) => file.strip_suffix(".kicad_sym").map(str::to_string),
        (LibKind::Footprints, [dir, file]) if file.ends_with(".kicad_mod") => {
            dir.strip_suffix(".pretty").map(str::to_string)
        }
        _ => None,
    }
}
