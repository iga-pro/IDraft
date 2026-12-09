//! Acceptance on the real official KiCad 10.0.8 libraries.
//!
//! Needs the two archives GitLab serves for the tag, in one folder:
//! `IDRAFT_KICAD_ARCHIVES=<dir>` with `kicad-symbols-10.0.8.tar.gz` and
//! `kicad-footprints-10.0.8.tar.gz`. Run with
//! `cargo test --release -p idraft-library --test kicad_official -- --ignored --nocapture`.
//!
//! The content is pinned by the exact counts. The archives' sha256 is only
//! printed: GitLab builds archives on the fly and their bytes may change.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use idraft_core::library::{ItemKind, LibraryApi, SearchHit, SearchRequest};
use idraft_library::official::KICAD_LIBRARY_VERSION;
use idraft_library::{COMMON_PARTS, Library};
use sha2::{Digest, Sha256};

const SYMBOLS: u64 = 22_911;
const FOOTPRINTS: u64 = 15_468;
const MAX_INGEST: Duration = Duration::from_secs(60);
const MAX_P95: Duration = Duration::from_millis(50);
const MAX_DB_BYTES: u64 = 200 * 1024 * 1024;

fn archives() -> (PathBuf, PathBuf) {
    let dir = std::env::var_os("IDRAFT_KICAD_ARCHIVES")
        .map(PathBuf::from)
        .expect("set IDRAFT_KICAD_ARCHIVES to the folder with the KiCad archives");
    let v = KICAD_LIBRARY_VERSION;
    let sym = dir.join(format!("kicad-symbols-{v}.tar.gz"));
    let fp = dir.join(format!("kicad-footprints-{v}.tar.gz"));
    for p in [&sym, &fp] {
        assert!(p.is_file(), "missing {}", p.display());
    }
    (sym, fp)
}

fn sha256(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    format!("{:x}", Sha256::digest(&bytes))
}

fn search(lib: &Library, query: &str, limit: u32) -> Vec<SearchHit> {
    let req = SearchRequest {
        query: query.into(),
        kind: None,
        library: None,
        package: None,
        limit: Some(limit),
        offset: None,
    };
    lib.search(&req)
        .unwrap_or_else(|e| panic!("{query}: {e:?}"))
        .hits
}

fn top5(lib: &Library, query: &str, pred: impl Fn(&SearchHit) -> bool) {
    let hits = search(lib, query, 5);
    assert!(
        hits.iter().any(&pred),
        "{query}: not in the top 5:\n{}",
        hits.iter()
            .map(|h| format!(
                "  {:?} {:?} {:?} {:?}",
                h.kind, h.symbol_id, h.footprint_id, h.value
            ))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn ids(db: &Path, table: &str) -> Vec<String> {
    let conn = rusqlite::Connection::open(db).unwrap();
    let mut st = conn.prepare(&format!("SELECT id FROM {table}")).unwrap();
    st.query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn file_size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

#[test]
#[ignore = "needs the official KiCad archives (IDRAFT_KICAD_ARCHIVES)"]
fn official_kicad_libraries() {
    let (sym, fp) = archives();
    println!("sha256 {}  {}", sha256(&sym), sym.display());
    println!("sha256 {}  {}", sha256(&fp), fp.display());

    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open(tmp.path());
    let t = Instant::now();
    let status = lib
        .ingest_archives(&sym, &fp, KICAD_LIBRARY_VERSION, &|_| {})
        .unwrap();
    let ingest = t.elapsed();
    println!(
        "ingest: {:.1} s, {} symbols, {} footprints, {} skipped",
        ingest.as_secs_f64(),
        status.symbols,
        status.footprints,
        status.skipped.len()
    );
    for s in &status.skipped {
        println!("  skipped {}: {}", s.path, s.error);
    }
    assert!(status.skipped.is_empty());
    assert_eq!((status.symbols, status.footprints), (SYMBOLS, FOOTPRINTS));
    assert!(ingest <= MAX_INGEST, "ingest took {ingest:?}");

    // Every item opens and draws.
    let db = tmp.path().join("library.sqlite");
    let sym_ids = ids(&db, "symbols");
    let fp_ids = ids(&db, "footprints");
    assert_eq!(
        (sym_ids.len() as u64, fp_ids.len() as u64),
        (SYMBOLS, FOOTPRINTS)
    );
    let t = Instant::now();
    for id in &sym_ids {
        let d = lib.symbol(id).unwrap_or_else(|e| panic!("{id}: {e:?}"));
        assert!(!d.views.is_empty(), "{id}: no views");
    }
    for id in &fp_ids {
        lib.footprint(id).unwrap_or_else(|e| panic!("{id}: {e:?}"));
    }
    println!("all details: {:.1} s", t.elapsed().as_secs_f64());

    for id in COMMON_PARTS {
        assert!(
            lib.symbol(id).is_ok(),
            "COMMON_PARTS names a missing symbol: {id}"
        );
    }

    // The reference board's parts, in the top 5.
    top5(&lib, "USB-C receptacle", |h| {
        h.symbol_id
            .as_deref()
            .is_some_and(|s| s.starts_with("Connector:USB_C_Receptacle"))
    });
    top5(&lib, "LDO 3.3V", |h| {
        matches!(
            h.symbol_id.as_deref(),
            Some("Regulator_Linear:AMS1117-3.3" | "Regulator_Linear:AP2112K-3.3")
        )
    });
    top5(&lib, "ESP32-C3", |h| {
        h.symbol_id.as_deref() == Some("RF_Module:ESP32-C3-WROOM-02")
    });
    top5(&lib, "светодиод 0603", |h| {
        h.kind == ItemKind::Part
            && h.symbol_id.as_deref() == Some("Device:LED")
            && h.footprint_id.as_deref() == Some("LED_SMD:LED_0603_1608Metric")
    });
    top5(&lib, "кнопка", |h| {
        h.symbol_id.as_deref() == Some("Switch:SW_Push")
    });
    top5(&lib, "резистор 10к 0603", |h| {
        h.kind == ItemKind::Part
            && h.symbol_id.as_deref() == Some("Device:R")
            && h.footprint_id.as_deref() == Some("Resistor_SMD:R_0603_1608Metric")
            && h.value.as_deref() == Some("10k")
    });

    // Speed: 200 mixed queries.
    const QUERIES: [&str; 20] = [
        "USB-C receptacle",
        "LDO 3.3V",
        "ESP32-C3",
        "светодиод 0603",
        "кнопка",
        "резистор 10к 0603",
        "capacitor 100n 0402",
        "SOT-23",
        "mosfet",
        "crystal 16MHz",
        "STM32F103",
        "电阻 4k7 0805",
        "ferrite bead",
        "conn 2x5",
        "TVS diode",
        "BME280",
        "0603",
        "op amp",
        "fuse 1206",
        "inductor 10u",
    ];
    let mut times = Vec::with_capacity(200);
    for i in 0..200 {
        let q = QUERIES[i % QUERIES.len()];
        let t = Instant::now();
        search(&lib, q, 20);
        times.push(t.elapsed());
    }
    times.sort();
    let p50 = times[times.len() / 2];
    let p95 = times[times.len() * 95 / 100];
    println!(
        "search: p50 {:.1} ms, p95 {:.1} ms, max {:.1} ms",
        p50.as_secs_f64() * 1e3,
        p95.as_secs_f64() * 1e3,
        times.last().unwrap().as_secs_f64() * 1e3
    );
    assert!(p95 <= MAX_P95, "p95 {p95:?}");

    drop(lib);
    let size = file_size(&db) + file_size(&tmp.path().join("library.sqlite-wal"));
    println!("database: {:.1} MB", size as f64 / 1048576.0);
    assert!(size <= MAX_DB_BYTES, "database is {size} bytes");
}
