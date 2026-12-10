//! PNG, SVG and PDF of a fixed scene, compared with goldens.
//!
//! `IDRAFT_BLESS=1 cargo test -p idraft-render --test output` rewrites the
//! goldens; look at them before committing.

use std::path::PathBuf;

use idraft_render::pdf::{PdfMeta, PdfPage, pdf};
use idraft_render::png::png;
use idraft_render::scene::{Chunk, Fill, Prim, Rect, Role, Scene, Theme};
use idraft_render::svg::svg;
use idraft_render::text::{HAlign, TextStyle, VAlign, outline};

const MM: i64 = 1_000_000;

fn p(x: f64, y: f64) -> [i64; 2] {
    [(x * MM as f64) as i64, (y * MM as f64) as i64]
}

/// A resistor-like body, a wire, an arc, a junction, a filled triangle and
/// some text, on a 60 × 40 mm area.
fn scene() -> Scene {
    let w = 152_400;
    Scene::new(vec![
        Chunk::new(
            "frame:s",
            vec![Prim::Rect {
                a: p(1.0, 1.0),
                b: p(59.0, 39.0),
                w,
                fill: Fill::None,
                role: Role::Frame,
            }],
        ),
        Chunk::new(
            "r1",
            vec![
                Prim::Rect {
                    a: p(10.0, 10.0),
                    b: p(14.0, 22.0),
                    w: 254_000,
                    fill: Fill::Background,
                    role: Role::Body,
                },
                Prim::Line {
                    a: p(12.0, 6.0),
                    b: p(12.0, 10.0),
                    w,
                    role: Role::Pin,
                },
                Prim::Path {
                    d: outline(
                        "R1 Ж",
                        p(16.0, 16.0),
                        &TextStyle {
                            size: 2 * MM,
                            h: HAlign::Left,
                            v: VAlign::Center,
                            angle: 0,
                        },
                    ),
                    w: 0,
                    fill: Fill::Solid,
                    role: Role::Field,
                },
            ],
        ),
        Chunk::new(
            "w1",
            vec![Prim::Line {
                a: p(12.0, 6.0),
                b: p(40.0, 6.0),
                w,
                role: Role::Wire,
            }],
        ),
        Chunk::new(
            "j1",
            vec![Prim::Circle {
                c: p(40.0, 6.0),
                r: 500_000,
                w: 0,
                fill: Fill::Solid,
                role: Role::Junction,
            }],
        ),
        Chunk::new(
            "a1",
            vec![Prim::Arc {
                start: p(30.0, 30.0),
                mid: p(35.0, 25.0),
                end: p(40.0, 30.0),
                w: 254_000,
                role: Role::Body,
            }],
        ),
        Chunk::new(
            "t1",
            vec![Prim::Poly {
                pts: vec![p(45.0, 20.0), p(55.0, 25.0), p(45.0, 30.0)],
                w,
                fill: Fill::Solid,
                role: Role::Power,
            }],
        ),
    ])
}

fn area() -> Rect {
    Rect {
        min: [0, 0],
        max: [60 * MM, 40 * MM],
    }
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn bless() -> bool {
    std::env::var("IDRAFT_BLESS").is_ok_and(|v| v == "1")
}

#[test]
fn png_matches_golden() {
    let bytes = png(&scene(), area(), 600, 400, &Theme::light());
    let path = golden("scene.png");
    if bless() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let got = tiny_skia::Pixmap::decode_png(&bytes).unwrap();
    let want = tiny_skia::Pixmap::load_png(&path).expect("golden scene.png (IDRAFT_BLESS=1)");
    assert_eq!((got.width(), got.height()), (600, 400));
    assert_eq!((want.width(), want.height()), (600, 400));
    let differ = got
        .data()
        .chunks(4)
        .zip(want.data().chunks(4))
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 16))
        .count();
    let total = 600 * 400;
    assert!(
        differ * 50 <= total,
        "{differ} of {total} pixels differ from the golden"
    );
    // Something was drawn: the wire's colour is present.
    let wire = Theme::light().color(Role::Wire);
    assert!(got.data().chunks(4).any(|px| px[..3] == wire[..3]));
}

#[test]
fn png_keeps_aspect_and_background() {
    // A tall image of a wide area: the margin above and below is background.
    let bytes = png(&scene(), area(), 300, 600, &Theme::dark());
    let px = tiny_skia::Pixmap::decode_png(&bytes).unwrap();
    let bg = Theme::dark().background;
    assert_eq!(&px.data()[..3], &bg[..3]);
    let last = px.data().len() - 4;
    assert_eq!(&px.data()[last..last + 3], &bg[..3]);
}

#[test]
fn svg_matches_golden() {
    let text = svg(&scene(), area(), &Theme::light());
    let path = golden("scene.svg");
    if bless() {
        std::fs::write(&path, &text).unwrap();
    }
    let want = std::fs::read_to_string(&path).expect("golden scene.svg (IDRAFT_BLESS=1)");
    assert_eq!(text, want);
    assert!(text.contains("viewBox=\"0 0 60 40\""));
    for owner in ["frame:s", "r1", "w1", "j1", "a1", "t1"] {
        assert!(
            text.contains(&format!("<g data-owner=\"{owner}\">")),
            "{owner}"
        );
    }
}

fn two_pages(monochrome: bool) -> Vec<u8> {
    let page = |title: &str| PdfPage {
        scene: scene(),
        area: area(),
        size_mm: [297.0, 210.0],
        title: title.into(),
    };
    pdf(
        &[page("Root"), page("Power")],
        &PdfMeta {
            title: "Test board".into(),
            author: "IDraft tests".into(),
            monochrome,
        },
    )
}

#[test]
fn pdf_is_valid() {
    let bytes = two_pages(false);
    assert!(bytes.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("xref") && text.contains("trailer"));
    assert!(text.contains("/Count 2"), "two pages");
    assert!(
        text.contains("(Root)") && text.contains("(Power)"),
        "bookmarks"
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("x.pdf");
    std::fs::write(&file, &bytes).unwrap();
    match std::process::Command::new("qpdf")
        .arg("--check")
        .arg(&file)
        .output()
    {
        Ok(out) => assert!(
            out.status.success(),
            "qpdf --check failed:\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        Err(_) => eprintln!("qpdf not found; structural checks only"),
    }
}

#[test]
fn pdf_monochrome_has_no_color_ops() {
    let colour = String::from_utf8_lossy(&two_pages(false)).into_owned();
    assert!(colour.contains(" rg") && colour.contains(" RG"));
    let mono = String::from_utf8_lossy(&two_pages(true)).into_owned();
    assert!(
        !mono.contains(" rg\n") && !mono.contains(" RG\n"),
        "colour operators in a monochrome PDF"
    );
    assert!(mono.contains(" g\n") && mono.contains(" G\n"));
}
