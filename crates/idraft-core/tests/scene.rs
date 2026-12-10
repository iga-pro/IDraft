//! The sheet scene and the schematic queries.

mod common;

use common::run;
use common::schbuild::{B, p};
use common::schlib::sch_engine;
use idraft_core::model::{Entity, EntityId};
use idraft_core::schematic::model::{BusEntry, LabelKind, NoConnect, Text};
use idraft_core::schematic::scene::{DEFAULT_LINE_WIDTH, TITLE_TEXT_SIZE, sheet_scene};
use idraft_core::schematic::units::{Pt, Rot, Transform, mm};
use idraft_kicad::Fill as KFill;
use idraft_kicad::view::{ViewItem, symbol_view};
use idraft_render::scene::{Chunk, Fill, PathCmd, Prim, Role};
use idraft_render::text::{HAlign, TextStyle, VAlign, outline};
use serde_json::json;

fn chunk<'a>(chunks: &'a [Chunk], owner: &EntityId) -> &'a Chunk {
    chunks
        .iter()
        .find(|c| c.owner == owner.0)
        .unwrap_or_else(|| panic!("no chunk for {}", owner.0))
}

fn width(w: f64) -> i64 {
    if w > 0.0 { mm(w) } else { DEFAULT_LINE_WIDTH }
}

fn fill(f: KFill) -> Fill {
    match f {
        KFill::None => Fill::None,
        KFill::Background => Fill::Background,
        KFill::Outline | KFill::Color => Fill::Solid,
    }
}

/// What the stage 3 preview draws, moved onto the sheet.
fn expected(view_items: &[ViewItem], t: &Transform) -> Vec<Prim> {
    let at = |q: [f64; 2]| {
        let r = t.apply(Pt::new(mm(q[0]), mm(q[1])));
        [r.x, r.y]
    };
    view_items
        .iter()
        .filter_map(|it| {
            Some(match it {
                ViewItem::Line { a, b, width: w, .. } => Prim::Line {
                    a: at(*a),
                    b: at(*b),
                    w: width(*w),
                    role: Role::Body,
                },
                ViewItem::Rect {
                    a,
                    b,
                    width: w,
                    fill: f,
                    ..
                } => Prim::Rect {
                    a: at(*a),
                    b: at(*b),
                    w: width(*w),
                    fill: fill(*f),
                    role: Role::Body,
                },
                ViewItem::Circle {
                    center,
                    radius,
                    width: w,
                    fill: f,
                    ..
                } => Prim::Circle {
                    c: at(*center),
                    r: mm(*radius),
                    w: width(*w),
                    fill: fill(*f),
                    role: Role::Body,
                },
                ViewItem::Arc {
                    start,
                    mid,
                    end,
                    width: w,
                    ..
                } => Prim::Arc {
                    start: at(*start),
                    mid: at(*mid),
                    end: at(*end),
                    w: width(*w),
                    role: Role::Body,
                },
                ViewItem::Poly {
                    points,
                    width: w,
                    fill: f,
                    ..
                } => Prim::Poly {
                    pts: points.iter().map(|q| at(*q)).collect(),
                    w: width(*w),
                    fill: fill(*f),
                    role: Role::Body,
                },
                ViewItem::Pin { a, b, .. } => Prim::Line {
                    a: at(*a),
                    b: at(*b),
                    w: DEFAULT_LINE_WIDTH,
                    role: Role::Pin,
                },
                _ => return None,
            })
        })
        .collect()
}

#[test]
fn symbol_chunk_matches_stage3_preview() {
    let mut b = B::new();
    let root = b.root.clone();
    for (lib_id, rot, unit) in [
        ("Basic:R", Rot::R0, 1),
        ("Basic:Op", Rot::R90, 1),
        ("Basic:Op", Rot::R0, 2),
    ] {
        let id = b.sym(&root, lib_id, "X1", "v", p(50.8, 50.8));
        let Some(Entity::Symbol(s)) = b.doc.entities.get_mut(&id) else {
            panic!()
        };
        s.transform.rot = rot;
        s.unit = unit;
        let s = s.clone();
        let mut sym = b.lib.get(lib_id).unwrap();
        sym.properties.clear();
        let view = symbol_view(&sym, s.unit, s.body_style);
        let scene = sheet_scene(&b.doc, &root, Some(std::slice::from_ref(&id)));
        let drawn: Vec<Prim> = chunk(&scene.chunks, &id)
            .prims
            .iter()
            .filter(|p| !matches!(p, Prim::Path { .. }))
            .cloned()
            .collect();
        assert_eq!(
            drawn,
            expected(&view.items, &s.transform),
            "{lib_id} {rot:?} unit {unit}"
        );
    }
}

#[test]
fn owners_filter_returns_only_those_chunks() {
    let mut b = B::new();
    let r = b.r("R1", p(50.8, 50.8));
    b.wire(&[p(50.8, 46.99), p(50.8, 38.1)]);
    b.label(LabelKind::Local, "SIG", p(50.8, 40.64));
    let wire = b
        .doc
        .entities
        .iter()
        .find(|(_, e)| matches!(e, Entity::Wire(_)))
        .unwrap()
        .0
        .clone();
    let all = sheet_scene(&b.doc, &b.root, None);
    // Every object on the sheet and the frame.
    assert_eq!(all.chunks.len(), 4);
    let some = sheet_scene(&b.doc, &b.root, Some(&[wire.clone(), r.clone()]));
    let mut owners: Vec<_> = some.chunks.iter().map(|c| c.owner.clone()).collect();
    owners.sort();
    let mut want = vec![wire.0.clone(), r.0.clone()];
    want.sort();
    assert_eq!(owners, want);
    assert_eq!(chunk(&some.chunks, &r), chunk(&all.chunks, &r));
    // The sheet's own id stands for its frame.
    let frame = sheet_scene(&b.doc, &b.root, Some(std::slice::from_ref(&b.root)));
    let owners: Vec<_> = frame.chunks.iter().map(|c| c.owner.clone()).collect();
    assert_eq!(owners, [format!("frame:{}", b.root.0)]);
}

/// True when `path` is `text`'s outline moved somewhere.
fn same_text(path: &[PathCmd], text: &[PathCmd]) -> bool {
    let (Some(PathCmd::M(a)), Some(PathCmd::M(b))) = (path.first(), text.first()) else {
        return false;
    };
    let d = [a[0] - b[0], a[1] - b[1]];
    let mv = |q: [i64; 2]| [q[0] + d[0], q[1] + d[1]];
    path.len() == text.len()
        && path.iter().zip(text).all(|(x, y)| {
            *x == match *y {
                PathCmd::M(q) => PathCmd::M(mv(q)),
                PathCmd::L(q) => PathCmd::L(mv(q)),
                PathCmd::Q(c, q) => PathCmd::Q(mv(c), mv(q)),
                PathCmd::C(c1, c2, q) => PathCmd::C(mv(c1), mv(c2), mv(q)),
                PathCmd::Z => PathCmd::Z,
            }
        })
}

#[test]
fn frame_chunk_has_title_block_text() {
    let mut b = B::new();
    let root = b.root.clone();
    if let Some(Entity::Sheet(s)) = b.doc.entities.get_mut(&root) {
        s.title_block.title = "PSU board".into();
    }
    let scene = sheet_scene(&b.doc, &root, None);
    let frame = scene
        .chunks
        .iter()
        .find(|c| c.owner == format!("frame:{}", root.0))
        .expect("frame chunk");
    let style = TextStyle {
        size: TITLE_TEXT_SIZE,
        h: HAlign::Left,
        v: VAlign::Bottom,
        angle: 0,
    };
    let title = outline("PSU board", [0, 0], &style);
    assert!(
        frame
            .prims
            .iter()
            .any(|p| matches!(p, Prim::Path { d, role: Role::Frame, .. } if same_text(d, &title))),
        "no title text in the frame"
    );
    // The paper outline: A4 landscape.
    assert!(frame.prims.contains(&Prim::Rect {
        a: [0, 0],
        b: [mm(297.0), mm(210.0)],
        w: DEFAULT_LINE_WIDTH,
        fill: Fill::None,
        role: Role::Frame,
    }));
}

#[test]
fn every_entity_type_has_a_chunk() {
    let mut b = B::new();
    let root = b.root.clone();
    let mut ids = vec![
        b.r("R1", p(50.8, 50.8)),
        b.sym(&root, "power:GND", "#PWR01", "GND", p(50.8, 63.5)),
        b.label(LabelKind::Local, "L", p(10.0, 10.0)),
        b.label(LabelKind::Global, "G", p(10.0, 20.0)),
        b.label(LabelKind::Hierarchical, "H", p(10.0, 30.0)),
    ];
    b.wire(&[p(0.0, 0.0), p(10.0, 0.0)]);
    b.bus_on(&root, p(0.0, 40.0), p(20.0, 40.0));
    b.junction(p(5.0, 0.0));
    b.child("Child", &[("IN", p(100.0, 22.54))]);
    ids.push(b.put(Entity::NoConnect(NoConnect {
        sheet: root.clone(),
        at: p(30.0, 30.0),
    })));
    ids.push(b.put(Entity::BusEntry(BusEntry {
        sheet: root.clone(),
        at: p(5.0, 40.0),
        size: p(2.54, 2.54),
    })));
    ids.push(b.put(Entity::Text(Text {
        sheet: root.clone(),
        text: "Note".into(),
        at: p(60.0, 10.0),
        rot: Rot::R0,
        size: mm(1.27),
    })));
    for (id, e) in &b.doc.entities {
        if e.sheet() == Some(&root) && !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    let scene = sheet_scene(&b.doc, &root, None);
    let mut types = std::collections::BTreeSet::new();
    for id in &ids {
        let c = chunk(&scene.chunks, id);
        assert!(
            !c.prims.is_empty() && !c.bbox.is_empty(),
            "{}",
            b.doc.entities[id].type_name()
        );
        types.insert(b.doc.entities[id].type_name());
    }
    assert_eq!(
        types.into_iter().collect::<Vec<_>>(),
        [
            "bus",
            "bus_entry",
            "junction",
            "label",
            "no_connect",
            "sheet_symbol",
            "symbol",
            "text",
            "wire"
        ]
    );
}

#[test]
fn attached_wires_lists_dragged_ends() {
    let (mut e, _) = sch_engine();
    let r = run(
        &mut e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:R", "at": [50.8, 50.8]}),
    );
    let w = run(
        &mut e,
        "sch_add_wire",
        json!({"points": [[50.8, 46.99], [50.8, 38.1]]}),
    );
    run(
        &mut e,
        "sch_add_wire",
        json!({"points": [[0, 0], [10.16, 0]]}),
    );
    let out = run(&mut e, "sch_attached_wires", json!({"ids": [r["id"]]}));
    assert_eq!(out["ends"], json!([{"wire": w["ids"][0], "end": "a"}]));
}

#[test]
fn queries_find_objects() {
    let (mut e, _) = sch_engine();
    let r = run(
        &mut e,
        "sch_add_symbol",
        json!({"lib_id": "Basic:R", "at": [50.8, 50.8], "properties": {"Reference": "R1", "Value": "10k"}}),
    );
    let w = run(
        &mut e,
        "sch_add_wire",
        json!({"points": [[50.8, 46.99], [50.8, 38.1]]}),
    );
    let l = run(
        &mut e,
        "sch_add_net_label",
        json!({"kind": "local", "text": "SIG", "at": [50.8, 40.64]}),
    );
    let sheets = run(&mut e, "sch_list_sheets", json!({}));
    let sheet = sheets["sheets"][0]["id"].clone();

    let all = run(&mut e, "sch_list", json!({"sheet": sheet}));
    let items = all["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    let sym = items.iter().find(|i| i["id"] == r["id"]).unwrap();
    assert_eq!(sym["type"], "symbol");
    assert!(sym["summary"].as_str().unwrap().contains("R1 10k"), "{sym}");
    let wires = run(&mut e, "sch_list", json!({"types": ["wire"]}));
    assert_eq!(wires["items"].as_array().unwrap().len(), 1);

    let got = run(&mut e, "sch_get", json!({"id": r["id"]}));
    assert_eq!(got["type"], "symbol");
    assert_eq!(got["entity"]["type"], "symbol");
    assert_eq!(got["pins"][0]["at"], json!([50.8, 46.99]));

    let ids = |v: &serde_json::Value| -> Vec<String> {
        v["ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect()
    };
    let at = run(
        &mut e,
        "sch_query",
        json!({"sheet": sheet, "at": [50.8, 50.8]}),
    );
    assert!(ids(&at).contains(&r["id"].as_str().unwrap().to_string()));
    let rect = run(
        &mut e,
        "sch_query",
        json!({"sheet": sheet, "rect": [[30, 30], [70, 70]]}),
    );
    assert_eq!(ids(&rect).len(), 3);
    let net = run(&mut e, "sch_query", json!({"sheet": sheet, "net": "/SIG"}));
    let mut want: Vec<String> = [&r["id"], &w["ids"][0], &l["id"]]
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect();
    want.sort();
    let mut got = ids(&net);
    got.sort();
    assert_eq!(got, want);
    let err = e
        .execute(
            "sch_query",
            json!({"sheet": sheet}),
            idraft_core::history::Origin::Human,
        )
        .unwrap_err();
    assert_eq!(err.code, idraft_core::ErrorCode::InvalidParams);
}

/// Spec budget: scene of a 500-symbol / 3000-wire sheet ≤ 200 ms, one
/// object's chunk ≤ 20 ms (release; CI runs core budget tests in release).
#[test]
#[cfg_attr(debug_assertions, ignore)]
fn scene_budget_500_symbols() {
    let mut b = B::new();
    let mut last = None;
    for i in 0..500 {
        let (x, y) = (12.7 * (i % 25) as f64, 20.32 * (i / 25) as f64);
        last = Some(b.r(&format!("R{i}"), p(x, y)));
        b.wire(&[p(x, y - 3.81), p(x, y - 6.35), p(x + 12.7, y - 6.35)]);
        b.wire(&[p(x, y + 3.81), p(x, y + 6.35), p(x + 12.7, y + 6.35)]);
        b.wire(&[p(x + 2.54, y), p(x + 5.08, y), p(x + 5.08, y + 2.54)]);
    }
    let t = std::time::Instant::now();
    let scene = sheet_scene(&b.doc, &b.root, None);
    let full = t.elapsed();
    assert_eq!(scene.chunks.len(), 500 + 3000 + 1);
    let id = last.unwrap();
    let t = std::time::Instant::now();
    let one = sheet_scene(&b.doc, &b.root, Some(&[id]));
    let part = t.elapsed();
    assert_eq!(one.chunks.len(), 1);
    eprintln!("scene: full {full:?}, one owner {part:?}");
    assert!(full.as_millis() <= 200, "full scene took {full:?}");
    assert!(part.as_millis() <= 20, "one chunk took {part:?}");
}

/// `[min x, min y, max x, max y]` of the field text of a symbol's chunk.
fn field_box(chunk: &Chunk) -> [i64; 4] {
    let mut b = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for p in &chunk.prims {
        if let Prim::Path {
            d,
            role: Role::Field,
            ..
        } = p
        {
            for c in d {
                for q in c.all_points() {
                    b = [
                        b[0].min(q[0]),
                        b[1].min(q[1]),
                        b[2].max(q[0]),
                        b[3].max(q[1]),
                    ];
                }
            }
        }
    }
    b
}

#[test]
fn field_drawn_with_its_size_and_justification() {
    use idraft_core::schematic::model::HJustify;
    let mut b = B::new();
    let root = b.root.clone();
    let id = b.sym(&root, "Basic:R", "R1", "v", p(50.8, 50.8));
    let Some(Entity::Symbol(s)) = b.doc.entities.get_mut(&id) else {
        panic!()
    };
    // Only the reference shows, 0.5 mm high, starting at x = 60 mm.
    s.fields.retain(|f| f.key == "Reference");
    s.fields[0].at = p(60.0, 40.0);
    s.fields[0].size = 500_000;
    s.fields[0].justify = HJustify::Left;
    let scene = sheet_scene(&b.doc, &root, Some(std::slice::from_ref(&id)));
    let [x0, y0, x1, y1] = field_box(chunk(&scene.chunks, &id));
    assert!(
        (x0 - mm(60.0)).abs() < 100_000,
        "starts at the anchor: {x0}"
    );
    assert!(x1 > mm(60.0) && x1 - x0 < 1_000_000, "{x0}..{x1}");
    assert!(y1 - y0 < 600_000, "letters 0.5 mm high: {}", y1 - y0);
}

#[test]
fn escaped_slash_is_drawn_as_a_slash() {
    let drawn = |text: &str| {
        let mut b = B::new();
        let root = b.root.clone();
        let id = b.label(LabelKind::Local, text, p(50.8, 50.8));
        let scene = sheet_scene(&b.doc, &root, Some(std::slice::from_ref(&id)));
        chunk(&scene.chunks, &id).prims.clone()
    };
    assert_eq!(drawn("VPP{slash}MCLR"), drawn("VPP/MCLR"));
}

/// Spec budget: a PNG screenshot of a 500-symbol / 3000-wire sheet, scene
/// included, ≤ 2 s at the default 1600×1000 (release).
#[test]
#[cfg_attr(debug_assertions, ignore)]
fn screenshot_budget_500_symbols() {
    let mut b = B::new();
    for i in 0..500 {
        let (x, y) = (12.7 * (i % 25) as f64, 20.32 * (i / 25) as f64);
        b.r(&format!("R{i}"), p(x, y));
        b.wire(&[p(x, y - 3.81), p(x, y - 6.35), p(x + 12.7, y - 6.35)]);
        b.wire(&[p(x, y + 3.81), p(x, y + 6.35), p(x + 12.7, y + 6.35)]);
        b.wire(&[p(x + 2.54, y), p(x + 5.08, y), p(x + 5.08, y + 2.54)]);
    }
    let t = std::time::Instant::now();
    let scene = sheet_scene(&b.doc, &b.root, None);
    let mut area = scene.chunks[0].bbox;
    for c in &scene.chunks {
        area.union(&c.bbox);
    }
    let bytes = idraft_render::png::png(
        &scene,
        area,
        1600,
        1000,
        &idraft_render::scene::Theme::light(),
    );
    let took = t.elapsed();
    assert_eq!(&bytes[1..4], b"PNG");
    eprintln!("screenshot: {took:?}");
    assert!(took.as_millis() <= 2000, "screenshot took {took:?}");
}
