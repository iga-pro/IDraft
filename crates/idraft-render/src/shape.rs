//! Primitives as plain outlines (moves, lines, cubic curves), shared by the
//! PNG, SVG and PDF writers so all three draw the same thing.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::scene::{Fill, P, PathCmd, Prim, Rect, Role, Theme, circle_through};

/// Stroke width used when a primitive gives none (0.15 mm).
pub const HAIRLINE: f64 = 150_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
    Z,
}

/// What fills a closed outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    /// The role's colour.
    Ink,
    /// The theme's body background.
    Body,
}

/// One primitive, ready to draw. Coordinates in nanometres.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub segs: Vec<Seg>,
    pub stroke: Option<f64>,
    pub fill: Option<Paint>,
    pub role: Role,
}

fn pf(p: P) -> (f64, f64) {
    (p[0] as f64, p[1] as f64)
}

/// Cubic curves of an arc around `c` with radius `r` from angle `a0`
/// through `sweep` radians (no leading move).
fn arc_segs(out: &mut Vec<Seg>, c: (f64, f64), r: f64, a0: f64, sweep: f64) {
    let n = (sweep.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let step = sweep / n as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let mut a = a0;
    for _ in 0..n {
        let b = a + step;
        let (ca, sa, cb, sb) = (a.cos(), a.sin(), b.cos(), b.sin());
        out.push(Seg::C(
            c.0 + r * (ca - k * sa),
            c.1 + r * (sa + k * ca),
            c.0 + r * (cb + k * sb),
            c.1 + r * (sb - k * cb),
            c.0 + r * cb,
            c.1 + r * sb,
        ));
        a = b;
    }
}

fn arc(start: P, mid: P, end: P) -> Vec<Seg> {
    let s = pf(start);
    let e = pf(end);
    let Some((c, r)) = circle_through(start, mid, end) else {
        return vec![Seg::M(s.0, s.1), Seg::L(e.0, e.1)];
    };
    let c = pf(c);
    let r = r as f64;
    let ang = |p: (f64, f64)| (p.1 - c.1).atan2(p.0 - c.0);
    let (a0, am, a1) = (ang(s), ang(pf(mid)), ang(e));
    let ccw = (a1 - a0).rem_euclid(TAU);
    let to_mid = (am - a0).rem_euclid(TAU);
    let sweep = if to_mid <= ccw { ccw } else { ccw - TAU };
    let mut out = vec![Seg::M(s.0, s.1)];
    arc_segs(&mut out, c, r, a0, sweep);
    out
}

fn circle(c: P, r: i64) -> Vec<Seg> {
    let (cx, cy) = pf(c);
    let r = r as f64;
    let mut out = vec![Seg::M(cx + r, cy)];
    arc_segs(&mut out, (cx, cy), r, 0.0, 2.0 * PI);
    out.push(Seg::Z);
    out
}

fn path(d: &[PathCmd]) -> Vec<Seg> {
    let mut out = Vec::with_capacity(d.len());
    let mut cur = (0.0, 0.0);
    for cmd in d {
        match *cmd {
            PathCmd::M(p) => {
                cur = pf(p);
                out.push(Seg::M(cur.0, cur.1));
            }
            PathCmd::L(p) => {
                cur = pf(p);
                out.push(Seg::L(cur.0, cur.1));
            }
            PathCmd::Q(q, p) => {
                let (q, p) = (pf(q), pf(p));
                out.push(Seg::C(
                    cur.0 + 2.0 / 3.0 * (q.0 - cur.0),
                    cur.1 + 2.0 / 3.0 * (q.1 - cur.1),
                    p.0 + 2.0 / 3.0 * (q.0 - p.0),
                    p.1 + 2.0 / 3.0 * (q.1 - p.1),
                    p.0,
                    p.1,
                ));
                cur = p;
            }
            PathCmd::C(a, b, p) => {
                let (a, b, p) = (pf(a), pf(b), pf(p));
                out.push(Seg::C(a.0, a.1, b.0, b.1, p.0, p.1));
                cur = p;
            }
            PathCmd::Z => out.push(Seg::Z),
        }
    }
    out
}

fn paint(f: Fill) -> Option<Paint> {
    match f {
        Fill::None => None,
        Fill::Solid => Some(Paint::Ink),
        Fill::Background => Some(Paint::Body),
    }
}

/// Stroke of a primitive that is drawn with lines: its width, or a hairline
/// when it gives none and has no fill.
fn line_width(w: i64, fill: Option<Paint>) -> Option<f64> {
    match (w, fill) {
        (w, _) if w > 0 => Some(w as f64),
        (_, None) => Some(HAIRLINE),
        _ => None,
    }
}

pub fn shape(p: &Prim) -> Shape {
    match p {
        Prim::Line { a, b, w, role } => {
            let (a, b) = (pf(*a), pf(*b));
            Shape {
                segs: vec![Seg::M(a.0, a.1), Seg::L(b.0, b.1)],
                stroke: line_width(*w, None),
                fill: None,
                role: *role,
            }
        }
        Prim::Arc {
            start,
            mid,
            end,
            w,
            role,
        } => Shape {
            segs: arc(*start, *mid, *end),
            stroke: line_width(*w, None),
            fill: None,
            role: *role,
        },
        Prim::Circle {
            c,
            r,
            w,
            fill,
            role,
        } => Shape {
            segs: circle(*c, *r),
            stroke: line_width(*w, paint(*fill)),
            fill: paint(*fill),
            role: *role,
        },
        Prim::Rect {
            a,
            b,
            w,
            fill,
            role,
        } => {
            let (a, b) = (pf(*a), pf(*b));
            Shape {
                segs: vec![
                    Seg::M(a.0, a.1),
                    Seg::L(b.0, a.1),
                    Seg::L(b.0, b.1),
                    Seg::L(a.0, b.1),
                    Seg::Z,
                ],
                stroke: line_width(*w, paint(*fill)),
                fill: paint(*fill),
                role: *role,
            }
        }
        Prim::Poly { pts, w, fill, role } => {
            let mut segs: Vec<Seg> = pts
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let (x, y) = pf(*p);
                    if i == 0 { Seg::M(x, y) } else { Seg::L(x, y) }
                })
                .collect();
            if *fill != Fill::None {
                segs.push(Seg::Z);
            }
            Shape {
                segs,
                stroke: line_width(*w, paint(*fill)),
                fill: paint(*fill),
                role: *role,
            }
        }
        Prim::Path { d, w, fill, role } => Shape {
            segs: path(d),
            stroke: (*w > 0).then_some(*w as f64),
            fill: paint(*fill),
            role: *role,
        },
    }
}

/// RGBA of a paint under `theme`.
pub fn color(theme: &Theme, role: Role, p: Paint) -> [u8; 4] {
    match p {
        Paint::Ink => theme.color(role),
        Paint::Body => theme.body_background,
    }
}

/// Maps scene nanometres into a target box, keeping the aspect ratio and
/// centring.
#[derive(Debug, Clone, Copy)]
pub struct Fit {
    pub scale: f64,
    pub dx: f64,
    pub dy: f64,
}

impl Fit {
    pub fn new(area: &Rect, width: f64, height: f64) -> Fit {
        let aw = (area.max[0] - area.min[0]).max(1) as f64;
        let ah = (area.max[1] - area.min[1]).max(1) as f64;
        let scale = (width / aw).min(height / ah);
        Fit {
            scale,
            dx: (width - aw * scale) / 2.0 - area.min[0] as f64 * scale,
            dy: (height - ah * scale) / 2.0 - area.min[1] as f64 * scale,
        }
    }

    pub fn x(&self, x: f64) -> f64 {
        x * self.scale + self.dx
    }

    pub fn y(&self, y: f64) -> f64 {
        y * self.scale + self.dy
    }
}

/// True when the boxes overlap.
pub fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.min[0] <= b.max[0] && b.min[0] <= a.max[0] && a.min[1] <= b.max[1] && b.min[1] <= a.max[1]
}
