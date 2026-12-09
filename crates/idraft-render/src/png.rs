//! Raster output (anti-aliased, via tiny-skia).

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint as SkPaint, Path, PathBuilder, Pixmap, Stroke,
    Transform,
};

use crate::scene::{Rect, Scene, Theme};
use crate::shape::{Fit, Seg, color, overlaps, shape};

/// Thinnest stroke drawn, in pixels, so small screenshots stay legible.
const MIN_STROKE_PX: f64 = 1.0;

fn sk_color(c: [u8; 4]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3])
}

fn build(segs: &[Seg], fit: &Fit) -> Option<Path> {
    let mut b = PathBuilder::new();
    let (x, y) = (|v: f64| fit.x(v) as f32, |v: f64| fit.y(v) as f32);
    for s in segs {
        match *s {
            Seg::M(a, c) => b.move_to(x(a), y(c)),
            Seg::L(a, c) => b.line_to(x(a), y(c)),
            Seg::C(a, c, d, e, f, g) => b.cubic_to(x(a), y(c), x(d), y(e), x(f), y(g)),
            Seg::Z => b.close(),
        }
    }
    b.finish()
}

/// Draws `area` of `scene` into a `width` × `height` PNG, fitted and
/// centred on the theme's background.
pub fn png(scene: &Scene, area: Rect, width: u32, height: u32, theme: &Theme) -> Vec<u8> {
    let mut pix = Pixmap::new(width.max(1), height.max(1)).expect("non-zero size");
    pix.fill(sk_color(theme.background));
    let fit = Fit::new(&area, f64::from(width.max(1)), f64::from(height.max(1)));
    for chunk in &scene.chunks {
        if !overlaps(&chunk.bbox, &area) {
            continue;
        }
        for prim in &chunk.prims {
            let s = shape(prim);
            let Some(path) = build(&s.segs, &fit) else {
                continue;
            };
            let mut paint = SkPaint {
                anti_alias: true,
                ..Default::default()
            };
            if let Some(f) = s.fill {
                paint.set_color(sk_color(color(theme, s.role, f)));
                pix.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            if let Some(w) = s.stroke {
                paint.set_color(sk_color(theme.color(s.role)));
                let stroke = Stroke {
                    width: (w * fit.scale).max(MIN_STROKE_PX) as f32,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                };
                pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
    }
    pix.encode_png()
        .expect("PNG encoding of an in-memory pixmap")
}
