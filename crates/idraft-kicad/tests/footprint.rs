use idraft_kicad::footprint::{PadKind, PadShape, parse_footprint_file};
use idraft_kicad::{Fill, Graphic};

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/footprints/Test.pretty/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn smd_resistor_pads_and_model() {
    let file = parse_footprint_file(&fixture("R_0603_1608Metric.kicad_mod")).unwrap();
    assert_eq!(file.version, 20260206);
    assert!(file.warnings.is_empty());
    let fp = file.footprint;
    assert_eq!(fp.name, "R_0603_1608Metric");
    assert_eq!(fp.attributes, vec!["smd"]);
    assert_eq!(fp.pads.len(), 2);
    let p1 = &fp.pads[0];
    assert_eq!(p1.number, "1");
    assert_eq!(p1.kind, PadKind::Smd);
    assert_eq!(p1.shape, PadShape::RoundRect { ratio: 0.25 });
    assert_eq!(p1.at, [-0.825, 0.0, 0.0]);
    assert_eq!(p1.size, [0.8, 0.95]);
    assert_eq!(p1.layers, vec!["F.Cu", "F.Paste", "F.Mask"]);
    assert!(p1.drill.is_none());
    assert_eq!(fp.models.len(), 1);
    let m = &fp.models[0];
    assert_eq!(
        m.path,
        "${KICAD10_3DMODEL_DIR}/Resistor_SMD.3dshapes/R_0603_1608Metric.step"
    );
    assert_eq!(m.scale, [1.0, 1.0, 1.0]);
    assert_eq!(m.rotate, [0.0, 0.0, 90.0]);
    assert!(!m.hidden);
}

#[test]
fn thru_hole_drill() {
    let fp = parse_footprint_file(&fixture("PinHeader_1x02.kicad_mod"))
        .unwrap()
        .footprint;
    assert_eq!(fp.pads[0].kind, PadKind::ThruHole);
    assert_eq!(fp.pads[0].shape, PadShape::Rect);
    assert_eq!(fp.pads[0].drill.as_ref().unwrap().diameter, 1.0);
    let oval = fp.pads[1].drill.as_ref().unwrap();
    assert_eq!(oval.oval, Some([1.0, 1.2]));
    assert_eq!(fp.pads[1].shape, PadShape::Oval);
    assert_eq!(fp.pads[1].at, [0.0, 2.54, 90.0]);
    assert_eq!(fp.pads[2].kind, PadKind::NpThruHole);
    assert!(matches!(fp.graphics[0].shape, Graphic::Circle { radius, .. } if radius == 1.5));
}

#[test]
fn custom_pad_primitives() {
    let fp = parse_footprint_file(&fixture("Custom.kicad_mod"))
        .unwrap()
        .footprint;
    let PadShape::Custom { primitives } = &fp.pads[0].shape else {
        panic!("{:?}", fp.pads[0].shape)
    };
    assert_eq!(primitives.len(), 2);
    assert!(
        matches!(&primitives[0], Graphic::Polyline { points, fill: Fill::Outline, .. } if points.len() == 4)
    );
    assert!(matches!(primitives[1], Graphic::Circle { radius, .. } if radius == 0.5));
    assert_eq!(fp.pads[1].shape, PadShape::Chamfered { ratio: 0.2 });
    assert_eq!(fp.pads[2].shape, PadShape::Trapezoid);
    assert_eq!(fp.pads[3].kind, PadKind::Connect);
    assert_eq!(fp.attributes, vec!["smd", "exclude_from_bom"]);
}

#[test]
fn graphics_keep_their_layer() {
    let fp = parse_footprint_file(&fixture("R_0603_1608Metric.kicad_mod"))
        .unwrap()
        .footprint;
    let layers: Vec<_> = fp.graphics.iter().map(|g| g.layer.as_str()).collect();
    assert_eq!(layers, vec!["F.SilkS", "F.CrtYd", "F.Fab"]);
    assert!(matches!(
        fp.graphics[1].shape,
        Graphic::Rectangle {
            fill: Fill::None,
            ..
        }
    ));
    assert!(matches!(&fp.graphics[2].shape, Graphic::Text { text, .. } if text == "${REFERENCE}"));
    let custom = parse_footprint_file(&fixture("Custom.kicad_mod"))
        .unwrap()
        .footprint;
    assert!(matches!(
        custom.graphics[0].shape,
        Graphic::Polyline {
            fill: Fill::Outline,
            ..
        }
    ));
    assert!(matches!(
        custom.graphics[1].shape,
        Graphic::Arc {
            mid: [0.0, -1.0],
            ..
        }
    ));
    assert!(
        matches!(&custom.graphics[2].shape, Graphic::TextBox { text, .. } if text == "Note 注释")
    );
}

#[test]
fn description_and_tags() {
    let fp = parse_footprint_file(&fixture("R_0603_1608Metric.kicad_mod"))
        .unwrap()
        .footprint;
    assert_eq!(
        fp.description,
        "Resistor SMD 0603 (1608 Metric), hand-written test footprint"
    );
    assert_eq!(fp.tags, "resistor");
    assert_eq!(fp.property("Value"), Some("R_0603_1608Metric"));
}

#[test]
fn kicad6_footprint_reads() {
    let file = parse_footprint_file(&fixture("Old6.kicad_mod")).unwrap();
    assert_eq!(file.version, 20211014);
    let fp = file.footprint;
    assert_eq!(fp.pads.len(), 1);
    assert!(matches!(fp.graphics[2].shape, Graphic::Polyline { stroke, .. } if stroke == 0.12));
    assert!(matches!(
        &fp.graphics[1].shape,
        Graphic::Text { hidden: true, .. }
    ));
    assert_eq!(fp.models[0].path, "${KISYS3DMOD}/Old.3dshapes/Old6.wrl");
}

#[test]
fn not_a_footprint_is_an_error() {
    assert!(parse_footprint_file("(kicad_symbol_lib (version 20211014))").is_err());
    assert!(parse_footprint_file("(footprint (version 20211014))").is_err());
}
