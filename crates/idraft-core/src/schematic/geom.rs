//! Where things are on a sheet: pin positions, outlines and the points
//! where wires may attach.

use idraft_kicad::symbol::Symbol;
use idraft_kicad::view::symbol_view;
use idraft_render::scene::Rect;

use super::model::{HJustify, LibSymbol, SymbolInstance};
use super::units::{Mirror, Pt, Rot, mm};
use crate::model::{Document, Entity, EntityId};

/// True when a library unit block belongs to the given unit and body style
/// (unit 0 and body style 0 are shared by all).
pub fn unit_matches(unit: u32, body_style: u32, want_unit: u32, want_style: u32) -> bool {
    (unit == 0 || unit == want_unit) && (body_style == 0 || body_style == want_style)
}

/// Number of units of a library symbol (at least 1).
pub fn unit_count(sym: &Symbol) -> u32 {
    sym.units.iter().map(|u| u.unit).max().unwrap_or(0).max(1)
}

/// True when the symbol has a De Morgan (second) body style.
pub fn has_body_style_2(sym: &Symbol) -> bool {
    sym.units.iter().any(|u| u.body_style == 2)
}

/// Connection points of the instance's pins, `(number, point)`, in library
/// order. Hidden pins are included: they still connect.
pub fn pin_points(inst: &SymbolInstance, lib: &LibSymbol) -> Vec<(String, Pt)> {
    lib.symbol
        .units
        .iter()
        .filter(|u| unit_matches(u.unit, u.body_style, inst.unit, inst.body_style))
        .flat_map(|u| u.pins.iter())
        .map(|p| {
            (
                p.number.clone(),
                inst.transform.apply_lib([p.at[0], p.at[1]]),
            )
        })
        .collect()
}

/// The drawing's outline on the sheet (body, pins and the library's
/// Reference/Value text).
pub fn symbol_bbox(inst: &SymbolInstance, lib: &LibSymbol) -> Rect {
    let view = symbol_view(&lib.symbol, inst.unit, inst.body_style);
    let [x0, y0, x1, y1] = view.bbox;
    let mut r = Rect::EMPTY;
    // The view is already y-down, so `apply` (not `apply_lib`).
    for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
        let p = inst.transform.apply(Pt::new(mm(x), mm(y)));
        r.add_point([p.x, p.y]);
    }
    for (_, p) in pin_points(inst, lib) {
        r.add_point([p.x, p.y]);
    }
    r
}

/// The library copy an instance draws.
pub fn lib_of<'a>(doc: &'a Document, inst: &SymbolInstance) -> Option<&'a LibSymbol> {
    match doc.entities.get(&inst.lib) {
        Some(Entity::LibSymbol(l)) => Some(l),
        _ => None,
    }
}

/// Points of an entity where a wire end can attach: pins, label and
/// junction anchors, sheet pins, wire ends.
pub fn connection_points(doc: &Document, id: &EntityId) -> Vec<Pt> {
    let Some(e) = doc.entities.get(id) else {
        return vec![];
    };
    match e {
        Entity::Symbol(s) => lib_of(doc, s)
            .map(|l| pin_points(s, l).into_iter().map(|(_, p)| p).collect())
            .unwrap_or_default(),
        Entity::Wire(w) | Entity::Bus(w) => vec![w.a, w.b],
        Entity::Junction(j) => vec![j.at],
        Entity::NoConnect(n) => vec![n.at],
        Entity::BusEntry(b) => vec![b.at, b.at + b.size],
        Entity::Label(l) => vec![l.at],
        Entity::SheetSymbol(s) => s.pins.iter().map(|p| p.at).collect(),
        _ => vec![],
    }
}

/// One wire end sitting on a connection point of the given entities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireEnd {
    pub wire: EntityId,
    /// `true` for end `a`, `false` for end `b`.
    pub is_a: bool,
    pub at: Pt,
}

/// Ends of wires (not buses) on the same sheet that sit on a connection
/// point of `ids`. Wires listed in `ids` themselves are left out.
pub fn attached_wire_ends(doc: &Document, ids: &[EntityId]) -> Vec<WireEnd> {
    let mut points: Vec<(EntityId, Pt)> = Vec::new();
    for id in ids {
        let Some(sheet) = doc.entities.get(id).and_then(Entity::sheet) else {
            continue;
        };
        for p in connection_points(doc, id) {
            points.push((sheet.clone(), p));
        }
    }
    let mut out = Vec::new();
    for (wid, e) in &doc.entities {
        let Entity::Wire(w) = e else { continue };
        if ids.contains(wid) {
            continue;
        }
        for (is_a, at) in [(true, w.a), (false, w.b)] {
            if points.iter().any(|(s, p)| *s == w.sheet && *p == at) {
                out.push(WireEnd {
                    wire: wid.clone(),
                    is_a,
                    at,
                });
            }
        }
    }
    out
}

/// True when `p` lies on segment `a`–`b` strictly between its ends.
pub fn on_interior(p: Pt, a: Pt, b: Pt) -> bool {
    if p == a || p == b || a == b {
        return false;
    }
    let (ab, ap) = (b - a, p - a);
    let cross = i128::from(ab.x) * i128::from(ap.y) - i128::from(ab.y) * i128::from(ap.x);
    if cross != 0 {
        return false;
    }
    let dot = i128::from(ab.x) * i128::from(ap.x) + i128::from(ab.y) * i128::from(ap.y);
    let len2 = i128::from(ab.x) * i128::from(ab.x) + i128::from(ab.y) * i128::from(ab.y);
    dot > 0 && dot < len2
}

/// `p` turned by `rot` about `c`.
pub fn rotate_about(p: Pt, c: Pt, rot: Rot) -> Pt {
    c + rot.turn(p - c)
}

/// `p` flipped by `m` about `c`.
pub fn mirror_about(p: Pt, c: Pt, m: Mirror) -> Pt {
    c + m.flip(p - c)
}

/// The orientation `(rot, mirror)` equal to "first `(rot, mirror)`, then
/// flip by `by`".
pub fn compose_mirror(rot: Rot, mirror: Mirror, by: Mirror) -> (Rot, Mirror) {
    let probes = [Pt::new(1000, 0), Pt::new(0, 1000)];
    let want: Vec<Pt> = probes
        .iter()
        .map(|p| by.flip(rot.turn(mirror.flip(*p))))
        .collect();
    for m in [Mirror::None, Mirror::X, Mirror::Y] {
        for r in [Rot::R0, Rot::R90, Rot::R180, Rot::R270] {
            let got: Vec<Pt> = probes.iter().map(|p| r.turn(m.flip(*p))).collect();
            if got == want {
                return (r, m);
            }
        }
    }
    unreachable!("rotations and mirrors form a closed group")
}

/// The rotation pointing a text the way `rot` did, after flipping by `by`
/// (text is never mirrored, only re-pointed).
pub fn mirror_direction(rot: Rot, by: Mirror) -> Rot {
    let want = by.flip(rot.turn(Pt::new(1000, 0)));
    [Rot::R0, Rot::R90, Rot::R180, Rot::R270]
        .into_iter()
        .find(|r| r.turn(Pt::new(1000, 0)) == want)
        .expect("axis-aligned")
}

/// Field text stays readable: upside-down and right-to-left angles fold
/// back to 0° and 90°.
pub fn readable(rot: Rot) -> Rot {
    match rot {
        Rot::R180 => Rot::R0,
        Rot::R270 => Rot::R90,
        r => r,
    }
}

/// The way a text drawn at `rot` grows from its anchor (`None`: centred).
pub fn growth(j: HJustify, rot: Rot) -> Option<Pt> {
    let reading = rot.turn(Pt::new(1000, 0));
    match j {
        HJustify::Left => Some(reading),
        HJustify::Right => Some(Pt::new(-reading.x, -reading.y)),
        HJustify::Center => None,
    }
}

/// The justification of a text drawn at `rot` that grows along `dir` from
/// its anchor: KiCad keeps a field's justification in the symbol's frame,
/// so turning or mirroring a part can make it grow the other way.
pub fn justify_growing(dir: Option<Pt>, rot: Rot) -> HJustify {
    let Some(d) = dir else {
        return HJustify::Center;
    };
    let reading = rot.turn(Pt::new(1000, 0));
    if d.x * reading.x + d.y * reading.y > 0 {
        HJustify::Left
    } else {
        HJustify::Right
    }
}

/// `p` rounded to the nearest multiple of `grid`.
pub fn snap(p: Pt, grid: i64) -> Pt {
    if grid <= 0 {
        return p;
    }
    let r = |v: i64| (v as f64 / grid as f64).round() as i64 * grid;
    Pt::new(r(p.x), r(p.y))
}
