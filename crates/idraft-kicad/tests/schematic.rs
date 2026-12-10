use idraft_kicad::schematic::{
    NEWEST_KNOWN_SCHEMATIC_VERSION, SchFile, SchLabelKind, parse_schematic,
};

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/sch/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

/// A minimal file around `body`, for one-kind tests.
fn wrap(body: &str) -> SchFile {
    parse_schematic(&format!(
        "(kicad_sch (version 20250114) (generator \"eeschema\") (uuid \"u\") (paper \"A4\") (lib_symbols) {body})"
    ))
    .unwrap()
}

#[test]
fn header_paper_and_title_block() {
    let f = parse_schematic(&fixture("root.kicad_sch")).unwrap();
    assert_eq!(f.version, 20250114);
    assert_eq!(
        f.uuid.as_deref(),
        Some("10000000-0000-0000-0000-000000000001")
    );
    assert_eq!(f.paper, "A4");
    assert_eq!(f.title_block.title, "Fixture");
    assert_eq!(f.title_block.rev, "A");
    assert_eq!(f.title_block.date, "2026-12-09");
    assert_eq!(f.title_block.company, "IgaTheDev");
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    assert!(f.skipped.is_empty(), "{:?}", f.skipped);
}

#[test]
fn lib_symbols_are_read() {
    let f = parse_schematic(&fixture("root.kicad_sch")).unwrap();
    let names: Vec<_> = f.lib_symbols.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Fix:R", "power:GND"]);
    let r = &f.lib_symbols[0];
    assert_eq!(r.pins().count(), 2);
    assert!(f.lib_symbols[1].power);
}

#[test]
fn symbols_with_instances() {
    let f = parse_schematic(&fixture("root.kicad_sch")).unwrap();
    assert_eq!(f.symbols.len(), 4);
    let r1 = &f.symbols[0];
    assert_eq!(r1.lib_id, "Fix:R");
    assert_eq!(r1.at, [100.0, 50.0, 0.0]);
    assert_eq!(r1.unit, 1);
    assert_eq!(r1.body_style, 1);
    assert_eq!(r1.mirror, None);
    assert_eq!(
        r1.uuid.as_deref(),
        Some("70000000-0000-0000-0000-000000000001")
    );
    assert_eq!(r1.property("Reference"), Some("R?"));
    assert_eq!(r1.property("Value"), Some("10k"));
    assert_eq!(r1.instances.len(), 1);
    assert_eq!(
        r1.instances[0].path,
        "/10000000-0000-0000-0000-000000000001"
    );
    assert_eq!(r1.instances[0].reference, "R1");
    assert_eq!(r1.instances[0].unit, Some(1));
    assert_eq!(f.symbols[1].at, [120.0, 50.0, 90.0]);
    let sub = parse_schematic(&fixture("sub.kicad_sch")).unwrap();
    let refs: Vec<_> = sub.symbols[0]
        .instances
        .iter()
        .map(|i| i.reference.as_str())
        .collect();
    assert_eq!(refs, ["R10", "R20", "R30"]);
}

#[test]
fn wires_junctions_and_no_connects() {
    let f = parse_schematic(&fixture("root.kicad_sch")).unwrap();
    assert_eq!(f.wires.len(), 5);
    assert_eq!(f.wires[0], [[100.0, 46.19], [100.0, 40.0]]);
    assert_eq!(f.junctions, [[95.0, 40.0]]);
    assert_eq!(f.no_connects, [[95.0, 27.38]]);
}

#[test]
fn buses_and_bus_entries() {
    let f = parse_schematic(&fixture("bus.kicad_sch")).unwrap();
    assert_eq!(f.buses, [[[50.0, 50.0], [80.0, 50.0]]]);
    assert_eq!(f.bus_entries.len(), 2);
    assert_eq!(f.bus_entries[0].at, [60.0, 50.0]);
    assert_eq!(f.bus_entries[0].size, [2.54, 2.54]);
    assert_eq!(f.wires.len(), 2);
}

#[test]
fn labels_of_every_kind() {
    let f = parse_schematic(&fixture("root.kicad_sch")).unwrap();
    let g = f.labels.iter().find(|l| l.text == "VIN").unwrap();
    assert_eq!(g.kind, SchLabelKind::Global);
    assert_eq!(g.shape, "input");
    assert_eq!(g.at, [90.0, 40.0, 180.0]);
    let l = f.labels.iter().find(|l| l.text == "N1").unwrap();
    assert_eq!(l.kind, SchLabelKind::Local);
    let sub = parse_schematic(&fixture("sub.kicad_sch")).unwrap();
    let h = &sub.labels[0];
    assert_eq!(h.kind, SchLabelKind::Hierarchical);
    assert_eq!((h.text.as_str(), h.shape.as_str()), ("OUT", "output"));
    assert_eq!(h.at, [50.0, 40.0, 90.0]);
}

#[test]
fn text_with_escapes() {
    let f = parse_schematic(&fixture("root.kicad_sch")).unwrap();
    assert_eq!(f.texts.len(), 1);
    assert_eq!(f.texts[0].text, "hello\nworld");
    assert_eq!(f.texts[0].at, [50.0, 150.0, 0.0]);
    assert_eq!(f.texts[0].size, 2.0);
}

#[test]
fn sheets_with_pins_and_pages() {
    let f = parse_schematic(&fixture("root.kicad_sch")).unwrap();
    assert_eq!(f.sheets.len(), 1);
    let s = &f.sheets[0];
    assert_eq!(
        s.uuid.as_deref(),
        Some("20000000-0000-0000-0000-000000000001")
    );
    assert_eq!((s.name.as_str(), s.file.as_str()), ("sub", "sub.kicad_sch"));
    assert_eq!(s.at, [150.0, 40.0]);
    assert_eq!(s.size, [20.0, 20.0]);
    assert_eq!(s.pins.len(), 1);
    assert_eq!(s.pins[0].name, "OUT");
    assert_eq!(s.pins[0].shape, "output");
    assert_eq!(s.pins[0].at, [150.0, 50.0, 180.0]);
    assert_eq!(s.instances[0].path, "/10000000-0000-0000-0000-000000000001");
    assert_eq!(s.instances[0].page, "2");
    assert_eq!(f.sheet_instances[0].path, "/");
    assert_eq!(f.sheet_instances[0].page, "1");
}

#[test]
fn kicad6_sheet_property_names() {
    let f = wrap(
        "(sheet (at 1 2) (size 3 4) (uuid s1)
           (property \"Sheet name\" \"Power\" (id 0) (at 1 1 0))
           (property \"Sheet file\" \"power.kicad_sch\" (id 1) (at 1 7 0))
           (pin \"EN\" input (at 1 3 180)))",
    );
    assert_eq!(f.sheets[0].name, "Power");
    assert_eq!(f.sheets[0].file, "power.kicad_sch");
    assert_eq!(f.sheets[0].pins[0].shape, "input");
}

#[test]
fn v6_reads() {
    let f = parse_schematic(&fixture("v6.kicad_sch")).unwrap();
    assert_eq!(f.version, 20211123);
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    assert_eq!(f.paper, "A3");
    let s = &f.symbols[0];
    assert_eq!(s.mirror.as_deref(), Some("x"));
    assert_eq!(s.body_style, 1);
    // Before KiCad 9.0.1 a lone `~` meant empty text.
    assert_eq!(s.property("Datasheet"), Some(""));
    assert_eq!(f.symbol_instances.len(), 1);
    assert_eq!(
        f.symbol_instances[0].path,
        "/60000000-0000-0000-0000-000000000001"
    );
    assert_eq!(f.symbol_instances[0].reference, "R7");
    assert_eq!(f.labels[0].text, "X");
    assert_eq!(f.wires.len(), 1);
}

#[test]
fn newer_reads_with_warning() {
    let f = parse_schematic(&fixture("future.kicad_sch")).unwrap();
    assert!(f.version > NEWEST_KNOWN_SCHEMATIC_VERSION);
    assert_eq!(f.wires.len(), 1);
    assert!(
        f.warnings.iter().any(|w| w.contains("newer")),
        "{:?}",
        f.warnings
    );
    assert!(
        f.warnings
            .iter()
            .any(|w| w.contains("frobnicate") && w.contains('2')),
        "{:?}",
        f.warnings
    );
}

#[test]
fn older_than_kicad6_is_refused() {
    let err = parse_schematic("(kicad_sch (version 20200310))").unwrap_err();
    assert!(err.message.contains("KiCad 6"), "{}", err.message);
    let err = parse_schematic("(kicad_symbol_lib (version 20211014))").unwrap_err();
    assert!(err.message.contains("schematic"), "{}", err.message);
}

#[test]
fn unsupported_items_are_counted() {
    let f = parse_schematic(&fixture("skipped.kicad_sch")).unwrap();
    let count = |k: &str| {
        f.skipped
            .iter()
            .find(|s| s.kind == k)
            .map_or(0, |s| s.count)
    };
    assert_eq!(count("image"), 1);
    assert_eq!(count("table"), 1);
    assert_eq!(count("text_box"), 1);
    assert_eq!(count("rule_area"), 1);
    assert_eq!(count("directive_label"), 2);
    assert_eq!(count("graphic"), 1);
    assert_eq!(count("bus_alias"), 0, "bus aliases are read");
    assert_eq!(
        f.bus_aliases,
        [("DATA".to_string(), vec!["D0".to_string(), "D1".to_string()])]
    );
    assert_eq!(f.texts.len(), 1);
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
}

#[test]
fn local_power_symbols_are_listed() {
    let f = parse_schematic(
        "(kicad_sch (version 20250227) (uuid u) (lib_symbols
           (symbol \"power:VL\" (power local) (symbol \"VL_1_1\" (pin power_in line (at 0 0 90) (length 0) (name \"VL\") (number \"1\"))))
           (symbol \"power:VG\" (power global) (symbol \"VG_1_1\" (pin power_in line (at 0 0 90) (length 0) (name \"VG\") (number \"1\"))))))",
    )
    .unwrap();
    assert!(f.lib_symbols.iter().all(|s| s.power));
    assert_eq!(f.local_power, ["power:VL"]);
}

#[test]
fn property_text_size_and_justify() {
    let f = wrap(
        r#"(symbol (lib_id "Fix:R") (at 40 50 0) (unit 1) (uuid "s")
            (property "Reference" "R1" (at 42 50 0) (effects (font (size 1.27 1.27)) (justify left)))
            (property "Footprint" "R_0603" (at 40 50 90) (effects (font (size 0.254 0.254)) (justify right bottom)))
            (property "Value" "1k" (at 40 52 0)))"#,
    );
    let props = &f.symbols[0].properties;
    let get = |k: &str| props.iter().find(|p| p.key == k).unwrap();
    assert_eq!(
        (get("Reference").size, get("Reference").justify.as_deref()),
        (1.27, Some("left"))
    );
    assert_eq!(
        (get("Footprint").size, get("Footprint").justify.as_deref()),
        (0.254, Some("right"))
    );
    assert_eq!(
        (get("Value").size, get("Value").justify.as_deref()),
        (1.27, None)
    );
}
