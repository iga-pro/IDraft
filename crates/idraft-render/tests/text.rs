//! Text becomes outlines that look the same on screen, in PNG, SVG and PDF.

use idraft_render::scene::PathCmd;
use idraft_render::text::{HAlign, TextStyle, VAlign, bbox_of, measure, outline};

const MM: i64 = 1_000_000;

fn style(h: HAlign, v: VAlign, angle: u32) -> TextStyle {
    TextStyle {
        size: 1_270_000,
        h,
        v,
        angle,
    }
}

#[test]
fn latin_and_cyrillic_have_outlines() {
    let path = outline(
        "R1 Резистор",
        [0, 0],
        &style(HAlign::Left, VAlign::Bottom, 0),
    );
    assert!(path.len() > 50, "{}", path.len());
    assert!(
        path.iter()
            .any(|c| matches!(c, PathCmd::Q(..) | PathCmd::C(..)))
    );
    // Every letter is found in the embedded font: no `.notdef` boxes.
    assert!(!idraft_render::text::has_missing_glyphs("R1 Резистор"));
}

#[test]
fn measure_grows_with_text() {
    let a = measure("R", 1_270_000);
    let b = measure("R10", 1_270_000);
    assert!(a > 0 && b > a, "{a} {b}");
    // Twice the size, twice the width.
    assert!((measure("R10", 2_540_000) - 2 * b).abs() <= 2);
}

#[test]
fn alignment_moves_bbox() {
    let at = [10 * MM, 10 * MM];
    let left = bbox_of(&outline("ABC", at, &style(HAlign::Left, VAlign::Bottom, 0)));
    let center = bbox_of(&outline(
        "ABC",
        at,
        &style(HAlign::Center, VAlign::Bottom, 0),
    ));
    let right = bbox_of(&outline(
        "ABC",
        at,
        &style(HAlign::Right, VAlign::Bottom, 0),
    ));
    assert!(left.min[0] >= at[0] - MM / 10, "{left:?}");
    assert!(right.max[0] <= at[0] + MM / 10, "{right:?}");
    let mid = (center.min[0] + center.max[0]) / 2;
    assert!((mid - at[0]).abs() < MM / 5, "{center:?}");
    // Baseline at `at`: capitals sit above it (y grows downwards).
    assert!(
        left.max[1] <= at[1] + MM / 20 && left.min[1] < at[1] - MM,
        "{left:?}"
    );
    let top = bbox_of(&outline("ABC", at, &style(HAlign::Left, VAlign::Top, 0)));
    assert!(top.min[1] >= at[1] - MM / 20, "{top:?}");
}

#[test]
fn rotation_90_swaps_axes() {
    let flat = bbox_of(&outline(
        "WIDE TEXT",
        [0, 0],
        &style(HAlign::Left, VAlign::Bottom, 0),
    ));
    let up = bbox_of(&outline(
        "WIDE TEXT",
        [0, 0],
        &style(HAlign::Left, VAlign::Bottom, 90),
    ));
    let w = |r: &idraft_render::scene::Rect| r.max[0] - r.min[0];
    let h = |r: &idraft_render::scene::Rect| r.max[1] - r.min[1];
    assert!(w(&flat) > 3 * h(&flat));
    assert!(h(&up) > 3 * w(&up), "{up:?}");
    // Counter-clockwise on screen: the text runs upwards from `at`.
    assert!(up.max[1] <= MM / 10 && up.min[1] < -MM, "{up:?}");
}

#[test]
fn missing_glyph_draws_box() {
    // A noncharacter: no font maps it (Unifont even maps unassigned ones).
    let c = "\u{10FFFF}";
    assert!(idraft_render::text::has_missing_glyphs(c));
    let path = outline(c, [0, 0], &style(HAlign::Left, VAlign::Bottom, 0));
    let b = bbox_of(&path);
    assert!(b.max[0] - b.min[0] > MM / 2, "{b:?}");
    assert!(b.max[1] - b.min[1] > MM, "{b:?}");
}

#[test]
fn path_serializes_compactly() {
    let json = serde_json::to_string(&vec![
        PathCmd::M([1, 2]),
        PathCmd::L([3, 4]),
        PathCmd::Q([5, 6], [7, 8]),
        PathCmd::Z,
    ])
    .unwrap();
    assert_eq!(json, r#"[["M",1,2],["L",3,4],["Q",5,6,7,8],["Z"]]"#);
    let back: Vec<PathCmd> = serde_json::from_str(&json).unwrap();
    assert_eq!(back.len(), 4);
}
