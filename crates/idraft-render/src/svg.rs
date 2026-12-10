//! Vector output: one `<g>` per object, coordinates in millimetres.

use std::fmt::Write;

use crate::scene::{Rect, Scene, Theme};
use crate::shape::{Seg, color, overlaps, shape};

/// Nanometres → millimetres, at most four decimals, no trailing zeros.
fn mm(v: f64) -> String {
    let s = format!("{:.4}", v / 1e6);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn hex(c: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn opacity(attr: &str, c: [u8; 4]) -> String {
    if c[3] == 255 {
        String::new()
    } else {
        format!(" {attr}=\"{}\"", mm(f64::from(c[3]) / 255.0 * 1e6))
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn d(segs: &[Seg]) -> String {
    let mut out = String::new();
    for s in segs {
        if !out.is_empty() {
            out.push(' ');
        }
        match *s {
            Seg::M(x, y) => write!(out, "M{} {}", mm(x), mm(y)),
            Seg::L(x, y) => write!(out, "L{} {}", mm(x), mm(y)),
            Seg::C(a, b, c, e, f, g) => write!(
                out,
                "C{} {} {} {} {} {}",
                mm(a),
                mm(b),
                mm(c),
                mm(e),
                mm(f),
                mm(g)
            ),
            Seg::Z => write!(out, "Z"),
        }
        .expect("write to String");
    }
    out
}

/// `area` of `scene` as an SVG document, sized in millimetres.
pub fn svg(scene: &Scene, area: Rect, theme: &Theme) -> String {
    let (x, y) = (area.min[0] as f64, area.min[1] as f64);
    let (w, h) = (
        (area.max[0] - area.min[0]) as f64,
        (area.max[1] - area.min[1]) as f64,
    );
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" width=\"{}mm\" height=\"{}mm\">",
        mm(x),
        mm(y),
        mm(w),
        mm(h),
        mm(w),
        mm(h)
    );
    let _ = writeln!(
        out,
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
        mm(x),
        mm(y),
        mm(w),
        mm(h),
        hex(theme.background)
    );
    for chunk in &scene.chunks {
        if !overlaps(&chunk.bbox, &area) {
            continue;
        }
        let _ = writeln!(out, "<g data-owner=\"{}\">", escape(&chunk.owner));
        for prim in &chunk.prims {
            let s = shape(prim);
            let mut attrs = String::new();
            match s.fill {
                Some(f) => {
                    let c = color(theme, s.role, f);
                    let _ = write!(attrs, " fill=\"{}\"{}", hex(c), opacity("fill-opacity", c));
                }
                None => attrs.push_str(" fill=\"none\""),
            }
            if let Some(w) = s.stroke {
                let c = theme.color(s.role);
                let _ = write!(
                    attrs,
                    " stroke=\"{}\"{} stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"",
                    hex(c),
                    opacity("stroke-opacity", c),
                    mm(w)
                );
            }
            let _ = writeln!(out, "<path d=\"{}\"{attrs}/>", d(&s.segs));
        }
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    out
}
