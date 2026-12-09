use idraft_kicad::symbol::{
    Fill, Graphic, NEWEST_KNOWN_SYMBOL_VERSION, parse_symbol_file, resolve_extends,
};

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/symbols/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn reads_properties_units_graphics_and_pins() {
    let file = parse_symbol_file(&fixture("Basic.kicad_sym")).unwrap();
    assert_eq!(file.version, 20251024);
    assert!(file.warnings.is_empty(), "{:?}", file.warnings);
    let r = file.symbols.iter().find(|s| s.name == "R").unwrap();
    assert_eq!(r.property("Value"), Some("R"));
    assert_eq!(r.property("ki_keywords"), Some("R res resistor"));
    assert_eq!(r.property("ki_fp_filters"), Some("R_*"));
    assert_eq!(r.property("Datasheet"), Some("~"));
    assert!(r.pin_numbers_hidden);
    assert!(!r.pin_names_hidden);
    assert!(r.in_bom && r.on_board && !r.power);
    let body = r.units.iter().find(|u| u.unit == 0).unwrap();
    assert!(matches!(
        body.graphics[0],
        Graphic::Rectangle { start: [-1.016, -2.54], end: [1.016, 2.54], stroke, fill: Fill::None } if stroke == 0.254
    ));
    let pins: Vec<_> = r.pins().collect();
    assert_eq!(pins.len(), 2);
    assert_eq!(pins[0].number, "1");
    assert_eq!(pins[0].electrical, "passive");
    assert_eq!(pins[0].shape, "line");
    assert_eq!(pins[0].at, [0.0, 3.81, 270.0]);
    assert_eq!(pins[0].length, 1.27);
    assert_eq!(r.unit_count(), 1);
}

#[test]
fn hide_flag_both_syntaxes() {
    let file = parse_symbol_file(&fixture("Basic.kicad_sym")).unwrap();
    let r = file.symbols.iter().find(|s| s.name == "R").unwrap();
    let hidden = |k: &str| r.properties.iter().find(|p| p.key == k).unwrap().hidden;
    assert!(hidden("Footprint"), "(hide yes)");
    assert!(hidden("Datasheet"), "bare hide inside effects");
    assert!(!hidden("Value"));
    let v6 = parse_symbol_file(&fixture("v6.kicad_sym")).unwrap();
    assert!(v6.symbols[0].pin_numbers_hidden && v6.symbols[0].pin_names_hidden);
}

#[test]
fn power_symbol_and_hidden_pin() {
    let file = parse_symbol_file(&fixture("Basic.kicad_sym")).unwrap();
    let gnd = file.symbols.iter().find(|s| s.name == "GND").unwrap();
    assert!(gnd.power);
    assert!(gnd.pin_names_hidden);
    let pin = gnd.pins().next().unwrap();
    assert!(pin.hidden);
    assert_eq!(pin.name, "GND");
}

#[test]
fn unit_and_body_style_from_subsymbol_name() {
    let file = parse_symbol_file(&fixture("Basic.kicad_symdir/Op.kicad_sym")).unwrap();
    let op = &file.symbols[0];
    let keys: Vec<_> = op.units.iter().map(|u| (u.unit, u.body_style)).collect();
    assert_eq!(keys, vec![(1, 1), (2, 1), (2, 2), (3, 1)]);
    assert_eq!(op.unit_count(), 3);
    assert_eq!(op.property("Description"), Some("Dual op amp, 运算放大器"));
    let u2 = &op.units[1];
    assert!(
        matches!(u2.graphics[0], Graphic::Circle { radius, fill: Fill::Outline, .. } if radius == 2.54)
    );
    assert!(matches!(
        u2.graphics[1],
        Graphic::Arc {
            mid: [2.54, 0.0],
            ..
        }
    ));
    let dm = &op.units[2];
    assert!(matches!(&dm.graphics[0], Graphic::Bezier { points, .. } if points.len() == 4));
    assert!(matches!(&dm.graphics[1], Graphic::Text { text, .. } if text == "DM"));
    assert!(
        matches!(&dm.graphics[2], Graphic::TextBox { text, start: [-2.0, 2.0], end: [2.0, 0.0], .. } if text == "Box text")
    );
    assert!(
        matches!(&op.units[0].graphics[0], Graphic::Polyline { fill: Fill::Background, points, .. } if points.len() == 4)
    );
}

#[test]
fn extends_takes_graphics_and_pins_from_parent() {
    let mut file = parse_symbol_file(&fixture("Basic.kicad_sym")).unwrap();
    let missing = resolve_extends(&mut file.symbols);
    assert!(missing.is_empty());
    let p = file
        .symbols
        .iter()
        .find(|s| s.name == "R_Precision")
        .unwrap();
    assert_eq!(p.extends.as_deref(), Some("R"));
    assert_eq!(p.pins().count(), 2);
    assert_eq!(p.units.len(), 2);
    assert!(p.pin_numbers_hidden);
    assert_eq!(p.property("Value"), Some("R_Precision"));
    assert_eq!(
        p.property("Description"),
        Some("Precision resistor, \"0.1%\" tolerance")
    );
    // Properties the child does not set come from the parent.
    assert_eq!(p.property("ki_keywords"), Some("R res resistor"));
}

#[test]
fn missing_parent_is_reported() {
    let mut file = parse_symbol_file(&fixture("Broken.kicad_sym")).unwrap();
    assert_eq!(
        resolve_extends(&mut file.symbols),
        vec!["Orphan".to_string()]
    );
}

#[test]
fn kicad6_file_reads() {
    let file = parse_symbol_file(&fixture("v6.kicad_sym")).unwrap();
    assert_eq!(file.version, 20211014);
    let c = &file.symbols[0];
    assert_eq!(c.property("ki_keywords"), Some("cap capacitor"));
    assert_eq!(c.pin_name_offset, 0.254);
    assert!(matches!(
        &c.units[0].graphics[1],
        Graphic::TextBox {
            start: [-1.0, -1.0],
            end: [1.0, 1.0],
            fill: Fill::Color,
            ..
        }
    ));
}

#[test]
fn newer_version_reads_with_one_warning() {
    let file = parse_symbol_file(&fixture("future.kicad_sym")).unwrap();
    assert!(file.version > NEWEST_KNOWN_SYMBOL_VERSION);
    assert_eq!(file.symbols[0].pins().count(), 1);
    assert_eq!(file.warnings.len(), 1, "{:?}", file.warnings);
}

#[test]
fn unknown_nodes_are_skipped() {
    let file = parse_symbol_file(&fixture("future.kicad_sym")).unwrap();
    assert_eq!(file.symbols[0].units[0].graphics.len(), 0);
}

#[test]
fn not_a_symbol_library_is_an_error() {
    assert!(parse_symbol_file("(footprint \"X\")").is_err());
    assert!(parse_symbol_file("(kicad_symbol_lib (version 20211014) (symbol))").is_err());
    let too_old = parse_symbol_file("(kicad_symbol_lib (version 20200101))").unwrap_err();
    assert!(too_old.message.contains("KiCad 6"), "{too_old}");
}
