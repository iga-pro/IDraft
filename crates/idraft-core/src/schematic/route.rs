//! Orthogonal wire routing on the sheet grid (A* with a turn penalty).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

use idraft_kicad::view::symbol_view;
use idraft_render::scene::Rect;

use super::geom::{connection_points, lib_of, pin_points};
use super::model::{LibSymbol, SymbolInstance};
use super::units::{Nm, Pt, mm};
use crate::model::{Document, Entity, EntityId};

/// Extra cost of a bend, in grid cells.
pub const TURN_PENALTY: u32 = 3;
/// How far beyond the two pins' box the search may wander, in cells.
pub const MARGIN_CELLS: i64 = 20;
/// Most nodes one search expands.
pub const MAX_EXPANDED: usize = 20_000;
/// Part outlines are shrunk by this much, so a path may run along the line
/// through their pin ends.
const SHRINK: Nm = 100_000;

/// What a new wire must keep clear of.
#[derive(Debug, Clone, Default)]
pub struct Obstacles {
    /// Part and sheet-box outlines (already shrunk): never entered.
    pub bodies: Vec<Rect>,
    /// Connection points (pins, wire ends, labels, junctions, flags): a
    /// path touching one would connect to it.
    pub points: HashSet<Pt>,
    /// Existing wire and bus segments: may be crossed at right angles, never
    /// run along.
    pub segments: Vec<(Pt, Pt)>,
}

/// The outline of a placed part: its drawing (fields left out) and pins.
pub fn part_outline(inst: &SymbolInstance, lib: &LibSymbol) -> Rect {
    let mut sym = lib.symbol.clone();
    sym.properties.clear();
    let view = symbol_view(&sym, inst.unit, inst.body_style);
    let [x0, y0, x1, y1] = view.bbox;
    let mut r = Rect::EMPTY;
    if view.bbox != [0.0; 4] {
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            let p = inst.transform.apply(Pt::new(mm(x), mm(y)));
            r.add_point([p.x, p.y]);
        }
    }
    for (_, p) in pin_points(inst, lib) {
        r.add_point([p.x, p.y]);
    }
    r
}

impl Obstacles {
    /// Everything on `sheet`.
    pub fn of_sheet(doc: &Document, sheet: &EntityId) -> Obstacles {
        let mut o = Obstacles::default();
        for (id, e) in &doc.entities {
            if e.sheet() != Some(sheet) {
                continue;
            }
            match e {
                Entity::Symbol(s) => {
                    if let Some(l) = lib_of(doc, s) {
                        o.bodies.push(part_outline(s, l).grown(-SHRINK));
                    }
                }
                Entity::SheetSymbol(b) => {
                    let mut r = Rect::EMPTY;
                    r.add_point([b.at.x, b.at.y]);
                    r.add_point([b.at.x + b.size.x, b.at.y + b.size.y]);
                    o.bodies.push(r.grown(-SHRINK));
                }
                Entity::Wire(w) | Entity::Bus(w) => o.segments.push((w.a, w.b)),
                _ => {}
            }
            o.points.extend(connection_points(doc, id));
        }
        o
    }
}

const DIRS: [(i64, i64); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// The cheapest orthogonal path from `from` to `to` on `grid`, as its
/// corners (both ends included), or `None` when there is none within the
/// search limits. Both ends must lie on the grid.
pub fn route(obs: &Obstacles, from: Pt, to: Pt, grid: Nm) -> Option<Vec<Pt>> {
    route_any(obs, &[from], &[to], grid)
}

/// Like [`route`], from any of `from` to any of `to` (each a set of points
/// already connected together, such as a pin and the wires on it). Points
/// off the grid are left out; `None` when none of either set is on it.
pub fn route_any(obs: &Obstacles, from: &[Pt], to: &[Pt], grid: Nm) -> Option<Vec<Pt>> {
    if grid <= 0 {
        return None;
    }
    let on_grid = |p: &&Pt| p.x % grid == 0 && p.y % grid == 0;
    let from: Vec<Pt> = from.iter().filter(on_grid).copied().collect();
    let to: Vec<Pt> = to.iter().filter(on_grid).copied().collect();
    if from.is_empty() || to.is_empty() {
        return None;
    }
    if let Some(p) = from.iter().find(|p| to.contains(p)) {
        return Some(vec![*p]);
    }
    let cell = |p: Pt| (p.x / grid, p.y / grid);
    let fcs: Vec<(i64, i64)> = from.iter().map(|p| cell(*p)).collect();
    let tcs: Vec<(i64, i64)> = to.iter().map(|p| cell(*p)).collect();
    let all = || fcs.iter().chain(&tcs);
    let x0 = all().map(|c| c.0).min()? - MARGIN_CELLS;
    let y0 = all().map(|c| c.1).min()? - MARGIN_CELLS;
    let w = (all().map(|c| c.0).max()? + MARGIN_CELLS - x0 + 1) as usize;
    let h = (all().map(|c| c.1).max()? + MARGIN_CELLS - y0 + 1) as usize;
    let n = w * h;
    let idx = |c: (i64, i64)| -> Option<usize> {
        let (dx, dy) = (c.0 - x0, c.1 - y0);
        (dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h)
            .then(|| dy as usize * w + dx as usize)
    };
    let pt = |c: (i64, i64)| Pt::new(c.0 * grid, c.1 * grid);

    // Cell flags.
    let mut blocked = vec![false; n];
    let mut on_h = vec![false; n];
    let mut on_v = vec![false; n];
    let (wx1, wy1) = (x0 + w as i64 - 1, y0 + h as i64 - 1);
    for r in &obs.bodies {
        if r.min[0] > r.max[0] || r.min[1] > r.max[1] {
            continue;
        }
        let cx0 = (r.min[0].div_euclid(grid) + 1).max(x0);
        let cx1 = r.max[0].div_euclid(grid).min(wx1);
        let cy0 = (r.min[1].div_euclid(grid) + 1).max(y0);
        let cy1 = r.max[1].div_euclid(grid).min(wy1);
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                let q = pt((cx, cy));
                if r.min[0] <= q.x
                    && q.x <= r.max[0]
                    && r.min[1] <= q.y
                    && q.y <= r.max[1]
                    && let Some(i) = idx((cx, cy))
                {
                    blocked[i] = true;
                }
            }
        }
    }
    for p in &obs.points {
        if p.x % grid == 0
            && p.y % grid == 0
            && let Some(i) = idx(cell(*p))
        {
            blocked[i] = true;
        }
    }
    for &(a, b) in &obs.segments {
        let (flags, fixed, lo, hi) = if a.y == b.y {
            (&mut on_h, a.y, a.x.min(b.x), a.x.max(b.x))
        } else if a.x == b.x {
            (&mut on_v, a.x, a.y.min(b.y), a.y.max(b.y))
        } else {
            continue;
        };
        if fixed % grid != 0 {
            continue;
        }
        let horizontal = a.y == b.y;
        let start = lo.div_euclid(grid) + i64::from(lo.rem_euclid(grid) != 0);
        for k in start..=hi.div_euclid(grid) {
            let c = if horizontal {
                (k, fixed / grid)
            } else {
                (fixed / grid, k)
            };
            if let Some(i) = idx(c) {
                flags[i] = true;
            }
        }
    }
    let mut target = vec![false; n];
    for c in &tcs {
        let i = idx(*c)?;
        blocked[i] = false;
        target[i] = true;
    }

    // A* over (cell, incoming direction); direction 4 = none (a start).
    let hcost = |c: (i64, i64)| -> u32 {
        tcs.iter()
            .map(|tc| {
                let (dx, dy) = ((c.0 - tc.0).abs(), (c.1 - tc.1).abs());
                (dx + dy) as u32 + if dx != 0 && dy != 0 { TURN_PENALTY } else { 0 }
            })
            .min()
            .unwrap_or(0)
    };
    let mut best = vec![u32::MAX; n * 5];
    let mut prev = vec![usize::MAX; n * 5];
    let mut heap = BinaryHeap::new();
    for c in &fcs {
        let fi = idx(*c)?;
        blocked[fi] = false;
        let s0 = fi * 5 + 4;
        best[s0] = 0;
        heap.push(Reverse((hcost(*c), 0u32, s0)));
    }
    let mut expanded = 0;
    let mut goal = None;
    while let Some(Reverse((_, g, s))) = heap.pop() {
        if g > best[s] {
            continue;
        }
        let (i, d) = (s / 5, s % 5);
        if target[i] {
            goal = Some(s);
            break;
        }
        expanded += 1;
        if expanded > MAX_EXPANDED {
            return None;
        }
        let c = (x0 + (i % w) as i64, y0 + (i / w) as i64);
        for (d2, (dx, dy)) in DIRS.iter().enumerate() {
            // No U-turns.
            if d < 4 && DIRS[d].0 == -dx && DIRS[d].1 == -dy {
                continue;
            }
            let nc = (c.0 + dx, c.1 + dy);
            let Some(j) = idx(nc) else { continue };
            if blocked[j] {
                continue;
            }
            let horizontal = *dy == 0;
            // Running along an existing segment.
            if (horizontal && on_h[i] && on_h[j]) || (!horizontal && on_v[i] && on_v[j]) {
                continue;
            }
            // (A bend on a segment would also run along it, so the check
            // above covers bends too.)
            let turn = d < 4 && d != d2;
            let ng = g + 1 + if turn { TURN_PENALTY } else { 0 };
            let ns = j * 5 + d2;
            if ng < best[ns] {
                best[ns] = ng;
                prev[ns] = s;
                heap.push(Reverse((ng + hcost(nc), ng, ns)));
            }
        }
    }
    let mut s = goal?;
    let mut cells = vec![s / 5];
    while prev[s] != usize::MAX {
        s = prev[s];
        cells.push(s / 5);
    }
    cells.reverse();
    let pts: Vec<Pt> = cells
        .iter()
        .map(|&i| pt((x0 + (i % w) as i64, y0 + (i / w) as i64)))
        .collect();
    // Keep the corners.
    let mut out = vec![pts[0]];
    for k in 1..pts.len() - 1 {
        let (a, b, c) = (pts[k - 1], pts[k], pts[k + 1]);
        if !((a.x == b.x && b.x == c.x) || (a.y == b.y && b.y == c.y)) {
            out.push(b);
        }
    }
    out.push(pts[pts.len() - 1]);
    Some(out)
}
