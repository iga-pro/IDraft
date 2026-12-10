//! Downloading the official KiCad libraries (from a local test server).

mod common;

use std::time::Duration;

use common::{Server, leftovers};
use idraft_core::error::ErrorCode;
use idraft_core::library::{ItemKind, JobKind, JobState, LibraryApi, SearchRequest, SourceKind};
use idraft_library::{Library, official};

const WAIT: Duration = Duration::from_secs(60);

fn open(server: &Server) -> (tempfile::TempDir, Library) {
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open_with_host(tmp.path(), &server.url);
    (tmp, lib)
}

fn install(lib: &Library, version: Option<&str>) -> idraft_core::library::JobStatus {
    let job = lib.install_official(version.map(Into::into)).unwrap();
    lib.wait(job, WAIT)
}

#[test]
fn urls() {
    assert_eq!(official::KICAD_LIBRARY_VERSION, "10.0.8");
    assert_eq!(
        official::archive_url("https://gitlab.com", "kicad-symbols", "10.0.8"),
        "https://gitlab.com/kicad/libraries/kicad-symbols/-/archive/10.0.8/kicad-symbols-10.0.8.tar.gz"
    );
    assert_eq!(
        official::model_url(
            "https://gitlab.com/",
            "10.0.8",
            "Resistor_SMD.3dshapes/R_0603_1608Metric.step"
        ),
        "https://gitlab.com/kicad/libraries/kicad-packages3D/-/raw/10.0.8/Resistor_SMD.3dshapes/R_0603_1608Metric.step"
    );
}

#[test]
fn install_official_from_local_server() {
    let server = Server::start();
    server.serve_official("10.0.8");
    let (tmp, lib) = open(&server);
    let st = install(&lib, None);
    assert_eq!(st.state, JobState::Done, "{:?}", st.error);
    assert_eq!(st.kind, JobKind::InstallOfficial);
    assert_eq!((st.symbols, st.footprints), (15, 8));
    assert!(st.skipped.is_empty(), "{:?}", st.skipped);

    let sources = lib.list().unwrap().sources;
    assert_eq!(sources.len(), 1);
    let src = &sources[0];
    assert_eq!(src.kind, SourceKind::Official);
    assert_eq!(src.version.as_deref(), Some("10.0.8"));
    assert_eq!(src.label, "KiCad 10.0.8");
    assert!(
        src.license
            .as_deref()
            .unwrap()
            .contains("Test license for kicad-symbols"),
        "{:?}",
        src.license
    );
    assert_eq!((src.symbols, src.footprints), (15, 8));
    assert!(leftovers(&tmp.path().join("tmp")).is_empty());

    let r = lib
        .search(&SearchRequest {
            query: "резистор 10к 0603".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(r.hits[0].kind, ItemKind::Part);
    assert_eq!(r.hits[0].symbol_id.as_deref(), Some("Device:R"));
}

#[test]
fn new_official_version_replaces_old_after_success() {
    let server = Server::start();
    server.serve_official("10.0.8");
    server.serve_official("10.0.9");
    let (_tmp, lib) = open(&server);
    assert_eq!(install(&lib, None).state, JobState::Done);
    let st = install(&lib, Some("10.0.9"));
    assert_eq!(st.state, JobState::Done, "{:?}", st.error);
    let sources = lib.list().unwrap().sources;
    assert_eq!(sources.len(), 1, "{sources:?}");
    assert_eq!(sources[0].version.as_deref(), Some("10.0.9"));
    // The new version takes the plain library names.
    assert_eq!(lib.symbol("Device:R").unwrap().library, "Device");
}

#[test]
fn failed_download_keeps_previous_index() {
    let server = Server::start();
    server.serve_official("10.0.8");
    // kicad-footprints 10.0.9 is not served: its download fails with 404.
    server.route(
        &common::archive_path("kicad-symbols", "10.0.9"),
        200,
        common::kicad_archive("kicad-symbols", "10.0.9"),
    );
    let (tmp, lib) = open(&server);
    assert_eq!(install(&lib, None).state, JobState::Done);

    let st = install(&lib, Some("10.0.9"));
    assert_eq!(st.state, JobState::Failed);
    let error = st.error.unwrap();
    assert!(error.contains("404"), "{error}");
    assert!(error.contains("127.0.0.1"), "{error}");

    let sources = lib.list().unwrap().sources;
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].version.as_deref(), Some("10.0.8"));
    assert_eq!((sources[0].symbols, sources[0].footprints), (15, 8));
    assert!(leftovers(&tmp.path().join("tmp")).is_empty());
}

#[test]
fn connection_cut_mid_download_keeps_previous_index() {
    let server = Server::start();
    server.serve_official("10.0.8");
    for repo in ["kicad-symbols", "kicad-footprints"] {
        server.route(
            &common::archive_path(repo, "10.0.9"),
            200,
            common::kicad_archive(repo, "10.0.9"),
        );
    }
    server.cut_route(
        &common::archive_path("kicad-footprints", "10.0.9"),
        common::kicad_archive("kicad-footprints", "10.0.9"),
    );
    let (tmp, lib) = open(&server);
    assert_eq!(install(&lib, None).state, JobState::Done);

    let st = install(&lib, Some("10.0.9"));
    assert_eq!(st.state, JobState::Failed);
    let error = st.error.unwrap();
    assert!(error.contains("127.0.0.1"), "{error}");

    let sources = lib.list().unwrap().sources;
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].version.as_deref(), Some("10.0.8"));
    assert_eq!((sources[0].symbols, sources[0].footprints), (15, 8));
    assert!(leftovers(&tmp.path().join("tmp")).is_empty());
}

#[test]
fn update_available_from_tags() {
    let server = Server::start();
    server.serve_official("10.0.8");
    let tags = "/api/v4/projects/kicad%2Flibraries%2Fkicad-symbols/repository/tags?per_page=100";
    server.route(
        tags,
        200,
        r#"[{"name":"10.1.0"},{"name":"10.0.10-rc1"},{"name":"10.0.9"},{"name":"9.0.7"},{"name":"10.0.7"}]"#,
    );
    let (_tmp, lib) = open(&server);
    // No official libraries yet: nothing to update, no request.
    assert_eq!(lib.check_for_update(true), None);
    assert_eq!(install(&lib, None).state, JobState::Done);

    assert_eq!(lib.check_for_update(true).as_deref(), Some("10.0.9"));
    assert_eq!(
        lib.list().unwrap().sources[0].update_available.as_deref(),
        Some("10.0.9")
    );
    // Checked less than a day ago: the answer comes from the database.
    assert_eq!(lib.check_for_update(false).as_deref(), Some("10.0.9"));
    assert_eq!(server.hits().iter().filter(|h| *h == tags).count(), 1);
}

#[test]
fn invalid_version_is_rejected() {
    let server = Server::start();
    let (_tmp, lib) = open(&server);
    for bad in ["10.0.8/../../x", "latest", "", "10.0"] {
        let err = lib.install_official(Some(bad.into())).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidParams, "{bad}");
    }
    assert!(server.hits().is_empty());
}

#[test]
fn official_indexed_by_an_older_reader_is_downloaded_again() {
    let server = Server::start();
    server.serve_official("10.0.8");
    let (tmp, lib) = open(&server);
    assert_eq!(install(&lib, None).state, JobState::Done);
    let downloads = |s: &Server| s.hits().iter().filter(|h| h.ends_with(".tar.gz")).count();
    assert_eq!(downloads(&server), 2);
    let refresh = |lib: &Library| lib.wait(lib.refresh(None).unwrap(), WAIT);
    assert_eq!(refresh(&lib).state, JobState::Done);
    assert_eq!(
        downloads(&server),
        2,
        "an up-to-date index is not fetched again"
    );

    // An index written by an IDraft that read KiCad files differently.
    let conn = rusqlite::Connection::open(tmp.path().join("library.sqlite")).unwrap();
    conn.execute("DELETE FROM meta WHERE key LIKE 'reader.%'", [])
        .unwrap();
    let st = refresh(&lib);
    assert_eq!(st.state, JobState::Done, "{:?}", st.error);
    assert!(st.skipped.is_empty(), "{:?}", st.skipped);
    assert_eq!(downloads(&server), 4, "the same version is read again");
    let sources = lib.list().unwrap().sources;
    assert_eq!(sources.len(), 1, "{sources:?}");
    assert_eq!(sources[0].version.as_deref(), Some("10.0.8"));
    assert_eq!((sources[0].symbols, sources[0].footprints), (15, 8));

    assert_eq!(refresh(&lib).state, JobState::Done);
    assert_eq!(downloads(&server), 4);
}
