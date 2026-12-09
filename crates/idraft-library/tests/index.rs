//! The SQLite index of KiCad library folders.

use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use idraft_core::library::{SourceKind, SourceState};
use idraft_library::Library;

const KICAD_FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../idraft-kicad/tests/fixtures"
);

fn fixture(rel: &str) -> PathBuf {
    Path::new(KICAD_FIXTURES).join(rel)
}

fn copy(rel: &str, to: &Path) {
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::copy(fixture(rel), to).unwrap();
}

/// 5 symbols in 3 libraries (`Basic`, `Ops`, `v6`) and 4 footprints in `Test`.
fn library_folder(root: &Path) {
    copy("symbols/Basic.kicad_sym", &root.join("Basic.kicad_sym"));
    copy(
        "symbols/Basic.kicad_symdir/Op.kicad_sym",
        &root.join("Ops.kicad_symdir/Op.kicad_sym"),
    );
    copy("symbols/v6.kicad_sym", &root.join("sub/v6.kicad_sym"));
    for f in ["R_0603_1608Metric", "PinHeader_1x02", "Custom", "Old6"] {
        copy(
            &format!("footprints/Test.pretty/{f}.kicad_mod"),
            &root.join(format!("Test.pretty/{f}.kicad_mod")),
        );
    }
}

struct Setup {
    _tmp: tempfile::TempDir,
    data: PathBuf,
    libs: PathBuf,
    lib: Library,
}

fn setup() -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let libs = tmp.path().join("libs");
    library_folder(&libs);
    let lib = Library::open(&data);
    Setup {
        _tmp: tmp,
        data,
        libs,
        lib,
    }
}

fn no_progress(_: f32) {}

fn db(data: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(data.join("library.sqlite")).unwrap()
}

fn ids(data: &Path, table: &str) -> Vec<String> {
    let conn = db(data);
    let mut stmt = conn
        .prepare(&format!("SELECT id FROM {table} ORDER BY id"))
        .unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn count(data: &Path, sql: &str) -> i64 {
    db(data).query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn add_folder_indexes_symbols_and_footprints() {
    let s = setup();
    let id = s
        .lib
        .add_source(SourceKind::Folder, &s.libs, "Mine")
        .unwrap();
    let status = s.lib.ingest_folder(id, &no_progress).unwrap();
    assert_eq!((status.symbols, status.footprints), (5, 4));
    assert!(status.skipped.is_empty(), "{:?}", status.skipped);

    let sources = s.lib.list_sources();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].label, "Mine");
    assert_eq!(sources[0].state, SourceState::Ready);
    assert_eq!((sources[0].symbols, sources[0].footprints), (5, 4));
    assert_eq!(count(&s.data, "SELECT count(*) FROM items_fts"), 9);
}

#[test]
fn symdir_and_single_file_both_indexed() {
    let s = setup();
    let id = s
        .lib
        .add_source(SourceKind::Folder, &s.libs, "Mine")
        .unwrap();
    s.lib.ingest_folder(id, &no_progress).unwrap();
    let conn = db(&s.data);
    let mut stmt = conn
        .prepare("SELECT DISTINCT library FROM symbols ORDER BY library")
        .unwrap();
    let libs: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(libs, ["Basic", "Ops", "v6"]);
}

#[test]
fn ids_are_library_colon_name() {
    let s = setup();
    let id = s
        .lib
        .add_source(SourceKind::Folder, &s.libs, "Mine")
        .unwrap();
    s.lib.ingest_folder(id, &no_progress).unwrap();
    assert_eq!(
        ids(&s.data, "symbols"),
        [
            "Basic:GND",
            "Basic:R",
            "Basic:R_Precision",
            "Ops:Op",
            "v6:C"
        ]
    );
    assert_eq!(
        ids(&s.data, "footprints"),
        [
            "Test:Custom",
            "Test:Old6",
            "Test:PinHeader_1x02",
            "Test:R_0603_1608Metric"
        ]
    );
    // A derived symbol is stored resolved: it has its parent's pins.
    let d = s.lib.symbol_details("Basic:R_Precision").unwrap();
    assert_eq!(d.library, "Basic");
    assert_eq!(d.symbol.pins().count(), 2);
    assert!(!d.views.is_empty());
}

#[test]
fn same_library_name_in_two_sources_gets_suffix() {
    let s = setup();
    let other = s.libs.parent().unwrap().join("other");
    copy("symbols/Basic.kicad_sym", &other.join("Basic.kicad_sym"));
    let a = s
        .lib
        .add_source(SourceKind::Folder, &s.libs, "Mine")
        .unwrap();
    s.lib.ingest_folder(a, &no_progress).unwrap();
    let b = s
        .lib
        .add_source(SourceKind::Folder, &other, "Other")
        .unwrap();
    s.lib.ingest_folder(b, &no_progress).unwrap();
    let all = ids(&s.data, "symbols");
    assert!(all.contains(&"Basic:R".to_string()));
    assert!(all.contains(&"Basic (Other):R".to_string()), "{all:?}");
    // Re-indexing the first source keeps its plain name.
    s.lib.refresh_source(a, &no_progress).unwrap();
    assert!(ids(&s.data, "symbols").contains(&"Basic:R".to_string()));
}

#[test]
fn unchanged_folder_is_not_reindexed() {
    let s = setup();
    let id = s
        .lib
        .add_source(SourceKind::Folder, &s.libs, "Mine")
        .unwrap();
    s.lib.ingest_folder(id, &no_progress).unwrap();
    let status = s.lib.refresh_source(id, &no_progress).unwrap();
    assert_eq!(status.message.as_deref(), Some("unchanged"));
    assert_eq!((status.symbols, status.footprints), (5, 4));
}

#[test]
fn changed_file_is_reindexed() {
    let s = setup();
    let id = s
        .lib
        .add_source(SourceKind::Folder, &s.libs, "Mine")
        .unwrap();
    s.lib.ingest_folder(id, &no_progress).unwrap();
    add_symbol(&s.libs.join("Basic.kicad_sym"), "Extra");
    let status = s.lib.refresh_source(id, &no_progress).unwrap();
    assert_eq!(status.message, None);
    assert_eq!(status.symbols, 6);
    assert!(ids(&s.data, "symbols").contains(&"Basic:Extra".to_string()));
}

/// Adds a minimal symbol before the closing paren of a library file.
fn add_symbol(file: &Path, name: &str) {
    let text = fs::read_to_string(file).unwrap();
    let end = text.rfind(')').unwrap();
    let extra = format!(
        "\t(symbol \"{name}\"\n\t\t(property \"Reference\" \"U\" (at 0 0 0) (effects (font (size 1.27 1.27))))\n\t)\n"
    );
    fs::write(file, format!("{}{}{}", &text[..end], extra, &text[end..])).unwrap();
}

#[test]
fn remove_source_drops_its_items() {
    let s = setup();
    let id = s
        .lib
        .add_source(SourceKind::Folder, &s.libs, "Mine")
        .unwrap();
    s.lib.ingest_folder(id, &no_progress).unwrap();
    s.lib.remove_source(id).unwrap();
    assert!(s.lib.list_sources().is_empty());
    for table in [
        "symbols",
        "footprints",
        "items_fts",
        "params",
        "files",
        "sources",
    ] {
        assert_eq!(
            count(&s.data, &format!("SELECT count(*) FROM {table}")),
            0,
            "{table}"
        );
    }
    // Removing again is not an error (the MCP tool is idempotent).
    s.lib.remove_source(id).unwrap();
}

#[test]
fn bad_file_is_skipped_with_reason() {
    let s = setup();
    fs::write(
        s.libs.join("Bad.kicad_sym"),
        "(kicad_symbol_lib (version 20251024)\n  (symbol \"X\"\n",
    )
    .unwrap();
    copy("symbols/Broken.kicad_sym", &s.libs.join("Broken.kicad_sym"));
    let id = s
        .lib
        .add_source(SourceKind::Folder, &s.libs, "Mine")
        .unwrap();
    let status = s.lib.ingest_folder(id, &no_progress).unwrap();
    assert_eq!((status.symbols, status.footprints), (5, 4));
    assert_eq!(status.skipped.len(), 2, "{:?}", status.skipped);
    let bad = status
        .skipped
        .iter()
        .find(|f| f.path.ends_with("Bad.kicad_sym"))
        .unwrap();
    assert!(bad.error.contains("line"), "{}", bad.error);
    let orphan = status
        .skipped
        .iter()
        .find(|f| f.path.ends_with("Broken.kicad_sym"))
        .unwrap();
    assert!(orphan.error.contains("Missing"), "{}", orphan.error);
}

#[test]
fn broken_database_is_recreated() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().to_path_buf();
    fs::write(
        data.join("library.sqlite"),
        b"this is not a database, honestly",
    )
    .unwrap();
    let lib = Library::open(&data);
    assert!(lib.list_sources().is_empty());
    assert!(data.join("library.sqlite.broken").exists());
    let libs = tmp.path().join("libs");
    library_folder(&libs);
    let id = lib.add_source(SourceKind::Folder, &libs, "Mine").unwrap();
    assert_eq!(lib.ingest_folder(id, &no_progress).unwrap().symbols, 5);
    drop(lib);

    // A database from an unknown future schema is set aside the same way.
    db(&data).pragma_update(None, "user_version", 99).unwrap();
    let lib = Library::open(&data);
    assert!(lib.list_sources().is_empty());
    assert_eq!(count(&data, "PRAGMA user_version"), 1);
}

#[test]
fn deleted_folder_marks_source_missing_and_keeps_items() {
    let s = setup();
    let id = s
        .lib
        .add_source(SourceKind::Folder, &s.libs, "Mine")
        .unwrap();
    s.lib.ingest_folder(id, &no_progress).unwrap();
    fs::remove_dir_all(&s.libs).unwrap();
    let status = s.lib.refresh_source(id, &no_progress).unwrap();
    assert_eq!(status.message.as_deref(), Some("missing"));
    let src = &s.lib.list_sources()[0];
    assert_eq!(src.state, SourceState::Missing);
    assert_eq!((src.symbols, src.footprints), (5, 4));
    assert!(s.lib.symbol_details("Basic:R").is_ok());

    // The folder comes back: the next refresh makes the source ready again.
    library_folder(&s.libs);
    s.lib.refresh_source(id, &no_progress).unwrap();
    assert_eq!(s.lib.list_sources()[0].state, SourceState::Ready);
}

#[test]
fn interrupted_ingest_keeps_previous_index() {
    let s = setup();
    let id = s
        .lib
        .add_source(SourceKind::Folder, &s.libs, "Mine")
        .unwrap();
    s.lib.ingest_folder(id, &no_progress).unwrap();
    add_symbol(&s.libs.join("Basic.kicad_sym"), "Extra");
    let crash = |p: f32| {
        if p > 0.6 {
            panic!("simulated crash at {p}");
        }
    };
    let result = catch_unwind(AssertUnwindSafe(|| s.lib.refresh_source(id, &crash)));
    assert!(result.is_err());

    let reopened = Library::open(&s.data);
    let src = &reopened.list_sources()[0];
    assert_eq!((src.symbols, src.footprints), (5, 4));
    assert_eq!(src.state, SourceState::Ready);
    assert!(!ids(&s.data, "symbols").contains(&"Basic:Extra".to_string()));
    // The library that saw the panic keeps working.
    assert_eq!(s.lib.list_sources()[0].symbols, 5);
}

#[test]
fn non_ascii_paths_and_text() {
    let tmp = tempfile::tempdir().unwrap();
    let libs = tmp.path().join("библиотеки 电子");
    fs::create_dir_all(&libs).unwrap();
    fs::write(
        libs.join("Мои.kicad_sym"),
        r#"(kicad_symbol_lib
	(version 20251024)
	(symbol "Резистор"
		(property "Reference" "R" (at 0 0 0) (effects (font (size 1.27 1.27))))
		(property "Description" "电阻 \"精密\" 1%" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
		(symbol "Резистор_1_1"
			(pin passive line (at 0 3.81 270) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
		)
	)
)
"#,
    )
    .unwrap();
    let lib = Library::open(&tmp.path().join("данные"));
    let id = lib
        .add_source(SourceKind::Folder, &libs, "Мои детали")
        .unwrap();
    let status = lib.ingest_folder(id, &no_progress).unwrap();
    assert_eq!(status.symbols, 1, "{:?}", status.skipped);
    let d = lib.symbol_details("Мои:Резистор").unwrap();
    assert_eq!(d.symbol.property("Description"), Some("电阻 \"精密\" 1%"));
    assert_eq!(lib.list_sources()[0].path.as_deref(), libs.to_str());
}
