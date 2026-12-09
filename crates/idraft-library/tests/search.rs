//! Text and parametric search over a hand-written mini library.

use std::path::Path;

use idraft_core::error::ErrorCode;
use idraft_core::library::{ItemKind, SearchHit, SearchRequest, SearchResponse, SourceKind};
use idraft_library::Library;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/search");

struct Indexed {
    _tmp: tempfile::TempDir,
    lib: Library,
}

fn indexed() -> Indexed {
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open(tmp.path());
    let id = lib
        .add_source(SourceKind::Folder, Path::new(FIXTURES), "Test")
        .unwrap();
    let status = lib.ingest_folder(id, &|_| {}).unwrap();
    assert!(status.skipped.is_empty(), "{:?}", status.skipped);
    assert_eq!((status.symbols, status.footprints), (15, 8));
    Indexed { _tmp: tmp, lib }
}

fn search(lib: &Library, query: &str) -> SearchResponse {
    lib.search(&SearchRequest {
        query: query.into(),
        ..Default::default()
    })
    .unwrap_or_else(|e| panic!("{query}: {e:?}"))
}

/// `symbol_id` for symbols and parts, `footprint_id` for footprints.
fn id(hit: &SearchHit) -> &str {
    hit.symbol_id
        .as_deref()
        .or(hit.footprint_id.as_deref())
        .unwrap()
}

fn position(hits: &[SearchHit], id_: &str) -> Option<usize> {
    hits.iter().position(|h| id(h) == id_)
}

#[test]
fn resistor_10k_0603_gives_part() {
    let ix = indexed();
    for query in ["resistor 10k 0603", "резистор 10к 0603", "电阻 10k 0603"] {
        let r = search(&ix.lib, query);
        let first = &r.hits[0];
        assert_eq!(first.kind, ItemKind::Part, "{query}: {:?}", r.hits);
        assert_eq!(first.symbol_id.as_deref(), Some("Device:R"), "{query}");
        assert_eq!(
            first.footprint_id.as_deref(),
            Some("Resistor_SMD:R_0603_1608Metric"),
            "{query}"
        );
        assert_eq!(first.value.as_deref(), Some("10k"), "{query}");
        assert_eq!(first.package.as_deref(), Some("0603"));
        assert_eq!(r.query.category.as_deref(), Some("resistor"));
        assert_eq!(r.query.value.as_deref(), Some("10k"));
        assert_eq!(r.query.package.as_deref(), Some("0603"));
        // Other packages and capacitor footprints are not offered as resistors.
        assert!(
            r.hits.iter().filter(|h| h.kind == ItemKind::Part).all(|h| h
                .footprint_id
                .as_deref()
                .unwrap()
                .contains("R_0603")),
            "{:?}",
            r.hits
        );
    }
}

#[test]
fn led_0603_in_russian() {
    let ix = indexed();
    let r = search(&ix.lib, "светодиод 0603");
    let first = &r.hits[0];
    assert_eq!(first.kind, ItemKind::Part, "{:?}", r.hits);
    assert_eq!(first.symbol_id.as_deref(), Some("Device:LED"));
    assert_eq!(
        first.footprint_id.as_deref(),
        Some("LED_SMD:LED_0603_1608Metric")
    );
    assert_eq!(first.value, None);
}

#[test]
fn ldo_3v3_finds_regulators() {
    let ix = indexed();
    let r = search(&ix.lib, "LDO 3.3V");
    let ams = position(&r.hits, "Regulator_Linear:AMS1117-3.3").expect("AMS1117");
    let ap = position(&r.hits, "Regulator_Linear:AP2112K-3.3").expect("AP2112K");
    let lm = position(&r.hits, "Regulator_Linear:LM7805_TO220").expect("LM7805");
    assert!(ams < 5 && ap < 5, "{:?}", r.hits);
    assert!(lm > ams && lm > ap, "{:?}", r.hits);
    let hit = &r.hits[ams];
    assert_eq!(hit.kind, ItemKind::Symbol);
    assert!(hit.params.contains(&"3.3V".to_string()), "{:?}", hit.params);
    assert_eq!(hit.package.as_deref(), Some("SOT-223-3"));
}

#[test]
fn esp32_c3() {
    let ix = indexed();
    for query in ["ESP32-C3", "esp32 c3", "esp32-c3 wroom"] {
        let r = search(&ix.lib, query);
        assert_eq!(id(&r.hits[0]), "RF_Module:ESP32-C3-WROOM-02", "{query}");
    }
}

#[test]
fn usb_c() {
    let ix = indexed();
    for query in ["USB-C", "usb c", "USB type-C разъём"] {
        let r = search(&ix.lib, query);
        assert!(
            position(&r.hits, "Connector:USB_C_Receptacle").is_some_and(|p| p < 5),
            "{query}: {:?}",
            r.hits
        );
    }
}

#[test]
fn button_russian() {
    let ix = indexed();
    for query in ["кнопка", "button", "按钮"] {
        let r = search(&ix.lib, query);
        assert_eq!(id(&r.hits[0]), "Switch:SW_Push", "{query}: {:?}", r.hits);
    }
}

#[test]
fn exact_name_first() {
    let ix = indexed();
    let r = search(&ix.lib, "R");
    assert_eq!(id(&r.hits[0]), "Device:R", "{:?}", r.hits);
    let r = search(&ix.lib, "r_small");
    assert_eq!(id(&r.hits[0]), "Device:R_Small");
    // A name prefix beats a match deeper in the description.
    let r = search(&ix.lib, "AMS");
    assert_eq!(id(&r.hits[0]), "Regulator_Linear:AMS1117-3.3");
}

#[test]
fn filters_kind_library_package() {
    let ix = indexed();
    let req = |kind, library: Option<&str>, package: Option<&str>| SearchRequest {
        query: "0603".into(),
        kind,
        library: library.map(Into::into),
        package: package.map(Into::into),
        ..Default::default()
    };
    // A bare package lists its footprints.
    let r = ix.lib.search(&req(None, None, None)).unwrap();
    let ids: Vec<&str> = r.hits.iter().map(id).collect();
    assert_eq!(
        ids,
        [
            "Capacitor_SMD:C_0603_1608Metric",
            "LED_SMD:LED_0603_1608Metric",
            "Resistor_SMD:R_0603_1608Metric"
        ]
    );
    let r = ix
        .lib
        .search(&req(None, Some("Resistor_SMD"), None))
        .unwrap();
    assert_eq!(r.hits.len(), 1);

    let r = ix
        .lib
        .search(&SearchRequest {
            query: "resistor".into(),
            kind: Some(ItemKind::Footprint),
            package: Some("0805".into()),
            ..Default::default()
        })
        .unwrap();
    let ids: Vec<&str> = r.hits.iter().map(id).collect();
    assert_eq!(ids, ["Resistor_SMD:R_0805_2012Metric"]);

    let r = ix
        .lib
        .search(&SearchRequest {
            query: "resistor 0603".into(),
            kind: Some(ItemKind::Symbol),
            ..Default::default()
        })
        .unwrap();
    assert!(r.hits.iter().all(|h| h.kind == ItemKind::Symbol));
    assert_eq!(id(&r.hits[0]), "Device:R");
}

#[test]
fn paging_and_total() {
    let ix = indexed();
    let all = search(&ix.lib, "regulator");
    assert_eq!(all.total, 4);
    let page = |offset, limit| {
        ix.lib
            .search(&SearchRequest {
                query: "regulator".into(),
                offset: Some(offset),
                limit: Some(limit),
                ..Default::default()
            })
            .unwrap()
    };
    let p1 = page(0, 2);
    let p2 = page(3, 2);
    assert_eq!((p1.total, p2.total), (4, 4));
    assert_eq!(p1.hits.len(), 2);
    assert_eq!(p2.hits.len(), 1);
    assert_eq!(p1.hits[0], all.hits[0]);
    assert_eq!(p2.hits[0], all.hits[3]);
    assert!(page(10, 2).hits.is_empty());
}

#[test]
fn empty_index_says_no_libraries() {
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open(tmp.path());
    let err = lib
        .search(&SearchRequest {
            query: "resistor".into(),
            ..Default::default()
        })
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NoLibraries);
    assert!(
        err.message.contains("library_install_official"),
        "{}",
        err.message
    );
}

#[test]
fn fts_syntax_is_harmless() {
    let ix = indexed();
    let long = "a".repeat(500);
    for query in [
        "\"",
        "*",
        "-",
        "AND",
        "OR",
        "NOT",
        "(",
        ")",
        "   ",
        "",
        "R AND",
        "NEAR(a b)",
        "col:val",
        "^R",
        "\"R\" OR \"C\"",
        "{name}: R",
        "R*",
        long.as_str(),
        "'; DROP TABLE symbols; --",
    ] {
        let r = search(&ix.lib, query);
        assert!(r.total as usize >= r.hits.len(), "{query}");
    }
    // The index survived.
    assert_eq!(id(&search(&ix.lib, "R").hits[0]), "Device:R");
}

#[test]
fn common_parts_rank_first_among_equals() {
    let ix = indexed();
    let r = search(&ix.lib, "LDO 3.3V");
    let mut top: Vec<&str> = r.hits[..2].iter().map(id).collect();
    top.sort();
    assert_eq!(
        top,
        [
            "Regulator_Linear:AMS1117-3.3",
            "Regulator_Linear:AP2112K-3.3"
        ],
        "{:?}",
        r.hits
    );
    assert!(position(&r.hits, "Regulator_Linear:LDO_3V3_Generic").is_some());
}

#[test]
fn specific_category_word_ranks_first() {
    let ix = indexed();
    let r = search(&ix.lib, "mosfet");
    assert_eq!(id(&r.hits[0]), "Transistor_FET:AO3400A", "{:?}", r.hits);
    let r = search(&ix.lib, "bjt");
    assert_eq!(id(&r.hits[0]), "Transistor_BJT:MMBT3904", "{:?}", r.hits);
}

#[test]
fn part_pins_match_footprint_pads() {
    let ix = indexed();
    let r = search(&ix.lib, "mosfet sot-23");
    let parts: Vec<&str> = r
        .hits
        .iter()
        .filter(|h| h.kind == ItemKind::Part)
        .map(|h| h.footprint_id.as_deref().unwrap())
        .collect();
    assert!(!parts.is_empty());
    assert!(
        parts.iter().all(|fp| *fp == "Package_TO_SOT_SMD:SOT-23"),
        "{:?}",
        r.hits
    );
    assert_eq!(
        r.hits[0].symbol_id.as_deref(),
        Some("Transistor_FET:AO3400A")
    );
}
