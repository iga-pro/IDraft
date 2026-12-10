//! Schematic entities in the document model and project format v2.

use idraft_core::model::{Document, Entity, EntityId};
use idraft_core::schematic::model::{
    Field, Frame, HJustify, Junction, Label, LabelKind, LabelShape, LibSymbol, Sheet,
    SymbolInstance, TitleBlock, Wire,
};
use idraft_core::schematic::units::{Mirror, Pt, Rot, Transform, mm, to_mm};
use idraft_core::{ErrorCode, FORMAT_VERSION, io};
use idraft_kicad::symbol::parse_symbol_file;

const BASIC: &str = include_str!("../../idraft-kicad/tests/fixtures/symbols/Basic.kicad_sym");

fn pt(x: f64, y: f64) -> Pt {
    Pt::new(mm(x), mm(y))
}

fn sheet(name: &str) -> Entity {
    Entity::Sheet(Sheet {
        name: name.into(),
        frame: Frame::A4,
        title_block: TitleBlock::default(),
        page: 1,
        parent: None,
    })
}

/// A document with one sheet, one resistor, a wire, a junction and a label.
fn sample() -> (Document, EntityId) {
    let mut doc = Document::new("Sample");
    let sheet_id = EntityId::new();
    doc.entities.insert(sheet_id.clone(), sheet("Root"));
    let symbol = parse_symbol_file(BASIC).unwrap().symbols.remove(0);
    let lib_id = EntityId::new();
    doc.entities.insert(
        lib_id.clone(),
        Entity::LibSymbol(LibSymbol {
            lib_id: format!("Basic:{}", symbol.name),
            library: "Basic".into(),
            symbol,
        }),
    );
    doc.entities.insert(
        EntityId::new(),
        Entity::Symbol(SymbolInstance {
            sheet: sheet_id.clone(),
            lib: lib_id,
            unit: 1,
            body_style: 1,
            transform: Transform {
                at: pt(25.4, 50.8),
                rot: Rot::R90,
                mirror: Mirror::None,
            },
            fields: vec![Field {
                key: "Reference".into(),
                value: "R1".into(),
                at: pt(27.94, 50.8),
                rot: Rot::R0,
                visible: true,
                size: 1_000_000,
                justify: HJustify::Left,
            }],
            in_bom: true,
            on_board: true,
        }),
    );
    doc.entities.insert(
        EntityId::new(),
        Entity::Wire(Wire {
            sheet: sheet_id.clone(),
            a: pt(0.0, 0.0),
            b: pt(12.7, 0.0),
        }),
    );
    doc.entities.insert(
        EntityId::new(),
        Entity::Junction(Junction {
            sheet: sheet_id.clone(),
            at: pt(6.35, 0.0),
        }),
    );
    doc.entities.insert(
        EntityId::new(),
        Entity::Label(Label {
            sheet: sheet_id.clone(),
            kind: LabelKind::Global,
            text: "SDA".into(),
            at: pt(12.7, 0.0),
            rot: Rot::R0,
            shape: LabelShape::Bidirectional,
        }),
    );
    (doc, sheet_id)
}

#[test]
fn mm_nm_round_trip() {
    for v in [0.000001, 1.27, -25.4, 1234.567891, 0.0] {
        let p = pt(v, -v);
        let json = serde_json::to_string(&p).unwrap();
        let back: Pt = serde_json::from_str(&json).unwrap();
        assert_eq!(back, p, "{v} → {json}");
        assert_eq!(to_mm(mm(v)), v);
    }
    assert_eq!(mm(1.27), 1_270_000);
    assert_eq!(
        serde_json::to_string(&pt(1.27, -2.54)).unwrap(),
        "[1.27,-2.54]"
    );
}

#[test]
fn transform_matches_kicad() {
    // Library point (0, 3.81) is above the origin (KiCad library y is up).
    let lib = [0.0, 3.81];
    let place = |rot, mirror| {
        Transform {
            at: pt(100.0, 100.0),
            rot,
            mirror,
        }
        .apply_lib(lib)
    };
    // y axis down on the sheet: "above" is a smaller y.
    assert_eq!(place(Rot::R0, Mirror::None), pt(100.0, 96.19));
    // Angles turn counter-clockwise on screen, as in KiCad: up → left.
    assert_eq!(place(Rot::R90, Mirror::None), pt(96.19, 100.0));
    assert_eq!(place(Rot::R180, Mirror::None), pt(100.0, 103.81));
    assert_eq!(place(Rot::R270, Mirror::None), pt(103.81, 100.0));
    // Mirror about the X axis flips up and down.
    assert_eq!(place(Rot::R0, Mirror::X), pt(100.0, 103.81));
    // Mirror about the Y axis keeps a point on the axis where it is.
    assert_eq!(place(Rot::R0, Mirror::Y), pt(100.0, 96.19));
}

#[test]
fn entities_save_and_open_unchanged() {
    let (doc, _) = sample();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.idraft");
    io::save(&doc, &path).unwrap();
    let back = io::load(&path).unwrap();
    assert_eq!(back, doc);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"format_version\": 2"), "{text}");
    assert!(text.contains("\"type\": \"wire\""), "{text}");
}

#[test]
fn save_twice_byte_identical() {
    let (doc, _) = sample();
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.idraft");
    let b = dir.path().join("b.idraft");
    io::save(&doc, &a).unwrap();
    io::save(&io::load(&a).unwrap(), &b).unwrap();
    assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
}

#[test]
fn v1_file_opens_and_saves_as_v2() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.idraft");
    std::fs::write(
        &path,
        r#"{"format":"idraft-project","format_version":1,
            "meta":{"id":"0b0f4f1e-1111-4222-8333-944455556666","name":"Old","created_at":"2026-12-01T10:00:00Z"},
            "entities":{}}"#,
    )
    .unwrap();
    let doc = io::load(&path).unwrap();
    assert_eq!(doc.meta.name, "Old");
    io::save(&doc, &path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&format!("\"format_version\": {FORMAT_VERSION}")));
    assert_eq!(FORMAT_VERSION, 2);
}

#[test]
fn newer_format_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.idraft");
    std::fs::write(
        &path,
        r#"{"format":"idraft-project","format_version":3,"meta":{},"entities":{}}"#,
    )
    .unwrap();
    assert_eq!(io::load(&path).unwrap_err().code, ErrorCode::FormatTooNew);
}

/// Saves `doc`, lets `edit` change the JSON, loads it back.
fn load_edited(
    doc: &Document,
    edit: impl FnOnce(&mut serde_json::Value),
) -> idraft_core::CoreError {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.idraft");
    io::save(doc, &path).unwrap();
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    edit(&mut v);
    std::fs::write(&path, v.to_string()).unwrap();
    io::load(&path).unwrap_err()
}

fn id_of(doc: &Document, pred: impl Fn(&Entity) -> bool) -> String {
    doc.entities
        .iter()
        .find(|(_, e)| pred(e))
        .map(|(id, _)| id.0.clone())
        .unwrap()
}

#[test]
fn hand_edited_file_errors() {
    let (doc, _) = sample();

    let wire = id_of(&doc, |e| matches!(e, Entity::Wire(_)));
    let e = load_edited(&doc, |v| v["entities"][&wire]["type"] = "spaceship".into());
    assert_eq!(e.code, ErrorCode::InvalidFile);
    assert!(e.message.contains(&wire), "{}", e.message);

    let inst = id_of(&doc, |e| matches!(e, Entity::Symbol(_)));
    let e = load_edited(&doc, |v| {
        v["entities"][&inst]["lib"] = "no-such-lib-symbol".into()
    });
    assert_eq!(e.code, ErrorCode::InvalidFile);
    assert!(e.message.contains(&inst), "{}", e.message);

    let e = load_edited(&doc, |v| {
        v["entities"][&wire]["sheet"] = "no-such-sheet".into()
    });
    assert_eq!(e.code, ErrorCode::InvalidFile);
    assert!(e.message.contains(&wire), "{}", e.message);
}
