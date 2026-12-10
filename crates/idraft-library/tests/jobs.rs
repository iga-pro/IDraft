//! Background jobs: one at a time, in order; folders; KiCad detection.

mod common;

use std::path::Path;
use std::time::Duration;

use common::{FIXTURES, Server, archive_path, kicad_archive};
use idraft_core::error::ErrorCode;
use idraft_core::library::{JobKind, JobState, LibraryApi, SourceKind};
use idraft_library::{Library, detect};

const WAIT: Duration = Duration::from_secs(60);

#[test]
fn jobs_run_one_after_another() {
    let server = Server::start();
    server.slow_route(
        &archive_path("kicad-symbols", "10.0.8"),
        200,
        kicad_archive("kicad-symbols", "10.0.8"),
        Duration::from_millis(500),
    );
    server.route(
        &archive_path("kicad-footprints", "10.0.8"),
        200,
        kicad_archive("kicad-footprints", "10.0.8"),
    );
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open_with_host(tmp.path(), &server.url);
    let a = lib.install_official(None).unwrap();
    let b = lib.add_folder(Path::new(FIXTURES).to_path_buf()).unwrap();
    assert_ne!(a, b);
    assert_eq!(lib.job(b).unwrap().state, JobState::Queued);
    assert!(matches!(
        lib.job(a).unwrap().state,
        JobState::Queued | JobState::Running
    ));
    let jobs = lib.list().unwrap().jobs;
    assert!(jobs.iter().any(|j| j.id == a) && jobs.iter().any(|j| j.id == b));

    let done_b = lib.wait(b, WAIT);
    assert_eq!(done_b.state, JobState::Done, "{:?}", done_b.error);
    assert_eq!(done_b.kind, JobKind::AddFolder);
    // FIFO: the earlier job finished first.
    assert_eq!(lib.job(a).unwrap().state, JobState::Done);
    assert_eq!(lib.list().unwrap().sources.len(), 2);
}

#[test]
fn add_folder_and_refresh_jobs() {
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open(tmp.path());
    let job = lib.add_folder(Path::new(FIXTURES).to_path_buf()).unwrap();
    let st = lib.wait(job, WAIT);
    assert_eq!(st.state, JobState::Done, "{:?}", st.error);
    assert_eq!((st.symbols, st.footprints), (15, 8));
    let src = &lib.list().unwrap().sources[0];
    assert_eq!(src.kind, SourceKind::Folder);
    assert_eq!(src.label, "search");

    let refresh = lib.refresh(None).unwrap();
    let st = lib.wait(refresh, WAIT);
    assert_eq!(st.state, JobState::Done, "{:?}", st.error);
    assert_eq!(st.kind, JobKind::Refresh);
    assert_eq!((st.symbols, st.footprints), (15, 8));

    let one = lib.refresh(Some(src.id)).unwrap();
    assert_eq!(lib.wait(one, WAIT).state, JobState::Done);
    assert_eq!(
        lib.refresh(Some(999)).unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[test]
fn add_folder_rejects_missing_path() {
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open(tmp.path());
    let err = lib.add_folder(tmp.path().join("nope")).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidParams);
    assert_eq!(lib.job(12345).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn removed_source_is_gone_after_its_queued_job() {
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open(tmp.path());
    let job = lib.add_folder(Path::new(FIXTURES).to_path_buf()).unwrap();
    let id = lib.list().unwrap().sources[0].id;
    lib.remove(id).unwrap();
    let st = lib.wait(job, WAIT);
    // Either the job ran first and its rows were removed, or it found the
    // source gone; never items without a source.
    assert!(matches!(st.state, JobState::Done | JobState::Failed));
    assert!(lib.list().unwrap().sources.is_empty());
    assert_eq!(
        lib.symbol("Device:R").unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[test]
fn detect_finds_share_kicad_dirs() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    let c = tmp.path().join("c");
    std::fs::create_dir_all(a.join("symbols")).unwrap();
    std::fs::create_dir_all(b.join("footprints")).unwrap();
    std::fs::create_dir_all(&c).unwrap();
    let found = detect::kicad_installs_in(&[a.clone(), b.clone(), c, tmp.path().join("none")]);
    assert_eq!(found, [a, b]);
}

#[test]
fn kicad_install_indexes_only_library_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let share = tmp.path().join("share/kicad");
    let fx = Path::new(FIXTURES);
    std::fs::create_dir_all(share.join("symbols/Device.kicad_symdir")).unwrap();
    std::fs::copy(
        fx.join("Device.kicad_symdir/R.kicad_sym"),
        share.join("symbols/Device.kicad_symdir/R.kicad_sym"),
    )
    .unwrap();
    std::fs::create_dir_all(share.join("demos/blinky")).unwrap();
    std::fs::copy(
        fx.join("Device.kicad_symdir/C.kicad_sym"),
        share.join("demos/blinky/blinky.kicad_sym"),
    )
    .unwrap();
    let lib = Library::open(&tmp.path().join("data"));
    let id = lib
        .add_source(SourceKind::KicadInstall, &share, "KiCad")
        .unwrap();
    let st = lib.ingest_folder(id, &|_| {}).unwrap();
    assert_eq!(st.symbols, 1);
    assert!(lib.symbol("Device:R").is_ok());
}

/// Forgets which reader filled the index, as in a database written by an
/// IDraft that read KiCad files differently.
fn forget_reader(dir: &Path) {
    let conn = rusqlite::Connection::open(dir.join("library.sqlite")).unwrap();
    conn.execute("DELETE FROM meta WHERE key LIKE 'reader.%'", [])
        .unwrap();
}

#[test]
fn folder_indexed_by_an_older_reader_is_indexed_again() {
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open(tmp.path());
    let job = lib.add_folder(Path::new(FIXTURES).to_path_buf()).unwrap();
    assert_eq!(lib.wait(job, WAIT).state, JobState::Done);
    let id = lib.list().unwrap().sources[0].id;
    let refresh = |lib: &Library| lib.wait(lib.refresh(Some(id)).unwrap(), WAIT);
    assert_eq!(refresh(&lib).message.as_deref(), Some("unchanged"));

    forget_reader(tmp.path());
    let st = refresh(&lib);
    assert_eq!(st.state, JobState::Done, "{:?}", st.error);
    assert_ne!(st.message.as_deref(), Some("unchanged"));
    assert_eq!((st.symbols, st.footprints), (15, 8));
    // Once read again, the folder is up to date.
    assert_eq!(refresh(&lib).message.as_deref(), Some("unchanged"));
}
