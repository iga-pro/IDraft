use idraft_kicad::footprint::parse_footprint_file;
use idraft_kicad::symbol::{Symbol, parse_symbol_file, resolve_extends};
use idraft_kicad::view::{View, ViewItem, footprint_view, symbol_view};

fn symbols(name: &str) -> Vec<Symbol> {
    let path = format!(
        "{}/tests/fixtures/symbols/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut s = parse_symbol_file(&std::fs::read_to_string(path).unwrap())
        .unwrap()
        .symbols;
    resolve_extends(&mut s);
    s
}

fn symbol(file: &str, name: &str) -> Symbol {
    symbols(file).into_iter().find(|s| s.name == name).unwrap()
}

fn fp_view(name: &str) -> View {
    let path = format!(
        "{}/tests/fixtures/footprints/Test.pretty/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    footprint_view(
        &parse_footprint_file(&std::fs::read_to_string(path).unwrap())
            .unwrap()
            .footprint,
    )
}

#[test]
fn symbol_y_axis_is_flipped() {
    let v = symbol_view(&symbol("Basic.kicad_sym", "R"), 1, 1);
    let pin = v
        .items
        .iter()
        .find_map(|i| match i {
            ViewItem::Pin { a, b, number, .. } if number == "1" => Some((*a, *b)),
            _ => None,
        })
        .unwrap();
    assert!((pin.0[1] - -3.81).abs() < 1e-9, "{pin:?}");
    assert!((pin.1[1] - -2.54).abs() < 1e-9, "{pin:?}");
    assert!(pin.0[0].abs() < 1e-9 && pin.1[0].abs() < 1e-9);
}

#[test]
fn unit_view_includes_shared_unit() {
    let v = symbol_view(&symbol("Basic.kicad_sym", "R"), 1, 1);
    assert!(
        v.items
            .iter()
            .any(|i| matches!(i, ViewItem::Rect { role, .. } if role == "body"))
    );
    assert_eq!(
        v.items
            .iter()
            .filter(|i| matches!(i, ViewItem::Pin { .. }))
            .count(),
        2
    );
    // Derived symbols draw their parent's body.
    let p = symbol_view(&symbol("Basic.kicad_sym", "R_Precision"), 1, 1);
    assert!(p.items.iter().any(|i| matches!(i, ViewItem::Rect { .. })));
}

#[test]
fn body_style_selects_drawing() {
    let op = symbol("Basic.kicad_symdir/Op.kicad_sym", "Op");
    let normal = symbol_view(&op, 2, 1);
    assert!(
        normal
            .items
            .iter()
            .any(|i| matches!(i, ViewItem::Circle { .. }))
    );
    let demorgan = symbol_view(&op, 2, 2);
    assert!(
        !demorgan
            .items
            .iter()
            .any(|i| matches!(i, ViewItem::Circle { .. }))
    );
    assert!(
        demorgan
            .items
            .iter()
            .any(|i| matches!(i, ViewItem::Poly { points, .. } if points.len() > 4)),
        "bezier sampled"
    );
    assert!(
        demorgan
            .items
            .iter()
            .any(|i| matches!(i, ViewItem::Text { text, .. } if text == "Box text"))
    );
}

#[test]
fn hidden_properties_not_drawn() {
    let v = symbol_view(&symbol("Basic.kicad_sym", "R"), 1, 1);
    let texts: Vec<_> = v
        .items
        .iter()
        .filter_map(|i| match i {
            ViewItem::Text { text, role, .. } if role == "text" => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, vec!["R", "R"], "Reference and Value only");
}

#[test]
fn bbox_covers_all_items() {
    let v = symbol_view(&symbol("Basic.kicad_sym", "R"), 1, 1);
    let [x0, y0, x1, y1] = v.bbox;
    assert!(x0 <= -1.016 && x1 >= 1.016, "{:?}", v.bbox);
    assert!(y0 <= -3.81 && y1 >= 3.81, "{:?}", v.bbox);
    let f = fp_view("R_0603_1608Metric.kicad_mod");
    assert!(
        f.bbox[0] <= -1.48 && f.bbox[2] >= 1.48 && f.bbox[1] <= -0.73,
        "{:?}",
        f.bbox
    );
}

#[test]
fn footprint_pads_and_layers() {
    let v = fp_view("R_0603_1608Metric.kicad_mod");
    let pads: Vec<_> = v
        .items
        .iter()
        .filter_map(|i| match i {
            ViewItem::Pad {
                number,
                shape,
                role,
                at,
                ..
            } => Some((number.as_str(), shape.as_str(), role.as_str(), at[0])),
            _ => None,
        })
        .collect();
    assert_eq!(
        pads,
        vec![
            ("1", "roundrect", "F.Cu", -0.825),
            ("2", "roundrect", "F.Cu", 0.825)
        ]
    );
    assert!(
        v.items
            .iter()
            .any(|i| matches!(i, ViewItem::Rect { role, .. } if role == "F.CrtYd"))
    );
    assert!(v.items.iter().any(
        |i| matches!(i, ViewItem::Text { text, role, .. } if text == "REF**" && role == "F.Fab")
    ));
    let th = fp_view("PinHeader_1x02.kicad_mod");
    assert!(
        th.items
            .iter()
            .any(|i| matches!(i, ViewItem::Pad { drill: Some(d), .. } if *d == 1.0))
    );
    let custom = fp_view("Custom.kicad_mod");
    assert!(
        custom
            .items
            .iter()
            .any(|i| matches!(i, ViewItem::Poly { role, .. } if role == "F.Cu")),
        "custom pad primitives drawn in copper"
    );
}

#[test]
fn bbox_of_empty_view_is_zero() {
    let mut r = symbol("Basic.kicad_sym", "R");
    r.units.clear();
    r.properties.clear();
    assert_eq!(symbol_view(&r, 1, 1).bbox, [0.0; 4]);
}
