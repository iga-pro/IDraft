//! A sheet as drawing primitives (spec §10): one chunk per object, owned
//! by its id, plus the frame (`frame:<sheet>`). Colours come from the
//! theme by role; text is already turned into outlines.

use std::collections::HashMap;

use idraft_kicad::Fill as KFill;
use idraft_kicad::view::{View, ViewItem, symbol_view};
use idraft_render::scene::{Chunk, Fill, P, Prim, Role, Scene};
use idraft_render::text::{HAlign, TextStyle, VAlign, measure, outline};

use super::geom::{lib_of, readable};
use super::model::{HJustify, Label, LabelKind, LabelShape, SheetSymbol, SymbolInstance};
use super::units::{Nm, Pt, Rot, mm};
use crate::model::{Document, Entity, EntityId};

/// Lines without a width of their own (KiCad's 6 mil).
pub const DEFAULT_LINE_WIDTH: Nm = 152_400;
pub const BUS_WIDTH: Nm = 304_800;
/// Field, label and pin text (KiCad's 50 mil).
pub const TEXT_SIZE: Nm = 1_270_000;
pub const TITLE_TEXT_SIZE: Nm = 2_000_000;
const JUNCTION_DIAMETER: Nm = 900_000;
const NO_CONNECT_SIZE: Nm = 1_270_000;
/// Gap between a line and text beside it.
const GAP: Nm = 254_000;
/// Margin between the paper edge and the frame border.
const FRAME_MARGIN: Nm = 5_000_000;

fn pt(p: Pt) -> P {
    [p.x, p.y]
}

fn width(w: f64) -> Nm {
    if w > 0.0 { mm(w) } else { DEFAULT_LINE_WIDTH }
}

fn fill(f: KFill) -> Fill {
    match f {
        KFill::None => Fill::None,
        KFill::Background => Fill::Background,
        KFill::Outline | KFill::Color => Fill::Solid,
    }
}

#[allow(clippy::too_many_arguments)] // a text's style fields read best spelled out at each call
fn text(
    out: &mut Vec<Prim>,
    s: &str,
    at: Pt,
    size: Nm,
    h: HAlign,
    v: VAlign,
    angle: u32,
    role: Role,
) {
    if s.trim().is_empty() {
        return;
    }
    let style = TextStyle { size, h, v, angle };
    out.push(Prim::Path {
        d: outline(s, pt(at), &style),
        w: 0,
        fill: Fill::Solid,
        role,
    });
}

/// Scene of a sheet. With `owners`, only their chunks (the sheet's own id
/// stands for its frame).
pub fn sheet_scene(doc: &Document, sheet: &EntityId, owners: Option<&[EntityId]>) -> Scene {
    let wanted = |id: &EntityId| owners.is_none_or(|o| o.contains(id));
    let mut views: HashMap<(EntityId, u32, u32), View> = HashMap::new();
    let mut ranked: Vec<(u8, &EntityId, Chunk)> = Vec::new();
    for (id, e) in &doc.entities {
        if e.sheet() != Some(sheet) || !wanted(id) {
            continue;
        }
        let mut prims = Vec::new();
        let rank = match e {
            Entity::SheetSymbol(b) => {
                sheet_box(&mut prims, doc, b);
                0
            }
            Entity::Symbol(s) => {
                symbol(&mut prims, doc, s, &mut views);
                1
            }
            Entity::Wire(w) => {
                prims.push(Prim::Line {
                    a: pt(w.a),
                    b: pt(w.b),
                    w: DEFAULT_LINE_WIDTH,
                    role: Role::Wire,
                });
                2
            }
            Entity::Bus(w) => {
                prims.push(Prim::Line {
                    a: pt(w.a),
                    b: pt(w.b),
                    w: BUS_WIDTH,
                    role: Role::Bus,
                });
                2
            }
            Entity::BusEntry(b) => {
                prims.push(Prim::Line {
                    a: pt(b.at),
                    b: pt(b.at + b.size),
                    w: DEFAULT_LINE_WIDTH,
                    role: Role::Wire,
                });
                2
            }
            Entity::Junction(j) => {
                prims.push(Prim::Circle {
                    c: pt(j.at),
                    r: JUNCTION_DIAMETER / 2,
                    w: 0,
                    fill: Fill::Solid,
                    role: Role::Junction,
                });
                3
            }
            Entity::NoConnect(n) => {
                let d = NO_CONNECT_SIZE / 2;
                for (a, b) in [((-d, -d), (d, d)), ((-d, d), (d, -d))] {
                    prims.push(Prim::Line {
                        a: pt(n.at + Pt::new(a.0, a.1)),
                        b: pt(n.at + Pt::new(b.0, b.1)),
                        w: DEFAULT_LINE_WIDTH,
                        role: Role::NoConnect,
                    });
                }
                3
            }
            Entity::Label(l) => {
                label(&mut prims, l);
                3
            }
            Entity::Text(t) => {
                text(
                    &mut prims,
                    &t.text,
                    t.at,
                    t.size,
                    HAlign::Left,
                    VAlign::Bottom,
                    readable(t.rot).degrees(),
                    Role::Text,
                );
                3
            }
            _ => continue,
        };
        ranked.push((rank, id, Chunk::new(id.0.clone(), prims)));
    }
    ranked.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    let mut chunks = Vec::with_capacity(ranked.len() + 1);
    if wanted(sheet)
        && let Some(f) = frame(doc, sheet)
    {
        chunks.push(f);
    }
    chunks.extend(ranked.into_iter().map(|(_, _, c)| c));
    Scene::new(chunks)
}

// ------------------------------------------------------------------ parts

fn symbol(
    out: &mut Vec<Prim>,
    doc: &Document,
    s: &SymbolInstance,
    views: &mut HashMap<(EntityId, u32, u32), View>,
) {
    let Some(lib) = lib_of(doc, s) else { return };
    let view = views
        .entry((s.lib.clone(), s.unit, s.body_style))
        .or_insert_with(|| {
            // Fields are drawn from the instance, not the library.
            let mut sym = lib.symbol.clone();
            sym.properties.clear();
            symbol_view(&sym, s.unit, s.body_style)
        });
    let power = lib.symbol.power;
    let body = if power { Role::Power } else { Role::Body };
    let t = &s.transform;
    let at = |q: [f64; 2]| pt(t.apply(Pt::new(mm(q[0]), mm(q[1]))));
    let mut texts = Vec::new();
    for it in &view.items {
        match it {
            ViewItem::Line { a, b, width: w, .. } => out.push(Prim::Line {
                a: at(*a),
                b: at(*b),
                w: width(*w),
                role: body,
            }),
            ViewItem::Rect {
                a,
                b,
                width: w,
                fill: f,
                ..
            } => out.push(Prim::Rect {
                a: at(*a),
                b: at(*b),
                w: width(*w),
                fill: fill(*f),
                role: body,
            }),
            ViewItem::Circle {
                center,
                radius,
                width: w,
                fill: f,
                ..
            } => out.push(Prim::Circle {
                c: at(*center),
                r: mm(*radius),
                w: width(*w),
                fill: fill(*f),
                role: body,
            }),
            ViewItem::Arc {
                start,
                mid,
                end,
                width: w,
                ..
            } => out.push(Prim::Arc {
                start: at(*start),
                mid: at(*mid),
                end: at(*end),
                w: width(*w),
                role: body,
            }),
            ViewItem::Poly {
                points,
                width: w,
                fill: f,
                ..
            } => out.push(Prim::Poly {
                pts: points.iter().map(|q| at(*q)).collect(),
                w: width(*w),
                fill: fill(*f),
                role: body,
            }),
            ViewItem::Text {
                at: q,
                text: s2,
                size,
                angle,
                ..
            } => {
                let turned = Rot::from_degrees(angle.round() as i64)
                    .unwrap_or_default()
                    .then(t.rot);
                let p = t.apply(Pt::new(mm(q[0]), mm(q[1])));
                text(
                    &mut texts,
                    s2,
                    p,
                    mm(*size),
                    HAlign::Center,
                    VAlign::Center,
                    readable(turned).degrees(),
                    body,
                );
            }
            ViewItem::Pin {
                a,
                b,
                number,
                name,
                number_visible,
                name_visible,
                ..
            } => {
                let (pa, pb) = (
                    t.apply(Pt::new(mm(a[0]), mm(a[1]))),
                    t.apply(Pt::new(mm(b[0]), mm(b[1]))),
                );
                out.push(Prim::Line {
                    a: pt(pa),
                    b: pt(pb),
                    w: DEFAULT_LINE_WIDTH,
                    role: if power { Role::Power } else { Role::Pin },
                });
                if !power {
                    pin_texts(
                        &mut texts,
                        pa,
                        pb,
                        number_visible.then_some(number.as_str()),
                        name_visible.then_some(name.as_str()),
                        mm(lib.symbol.pin_name_offset),
                    );
                }
            }
            ViewItem::Pad { .. } => {}
        }
    }
    out.extend(texts);
    for f in &s.fields {
        if !f.visible || f.value == "~" {
            continue;
        }
        let role = if power { Role::Power } else { Role::Field };
        let h = match f.justify {
            HJustify::Left => HAlign::Left,
            HJustify::Center => HAlign::Center,
            HJustify::Right => HAlign::Right,
        };
        text(
            out,
            &f.value,
            f.at,
            f.size,
            h,
            VAlign::Center,
            f.rot.degrees(),
            role,
        );
    }
}

/// Pin number beside the pin line; pin name inside the body (or on the
/// other side of the line when the symbol puts names outside).
fn pin_texts(
    out: &mut Vec<Prim>,
    a: Pt,
    b: Pt,
    number: Option<&str>,
    name: Option<&str>,
    offset: Nm,
) {
    let horizontal = a.y == b.y;
    let mid = Pt::new((a.x + b.x) / 2, (a.y + b.y) / 2);
    let angle = if horizontal { 0 } else { 90 };
    let side = |d: Nm| {
        if horizontal {
            Pt::new(0, d)
        } else {
            Pt::new(d, 0)
        }
    };
    if let Some(n) = number {
        text(
            out,
            n,
            mid + side(-GAP),
            TEXT_SIZE,
            HAlign::Center,
            VAlign::Bottom,
            angle,
            Role::PinNumber,
        );
    }
    let Some(n) = name else { return };
    if offset > 0 {
        let dir = Pt::new((b.x - a.x).signum(), (b.y - a.y).signum());
        let at = b + Pt::new(dir.x * offset, dir.y * offset);
        let h = match (horizontal, dir.x > 0, dir.y < 0) {
            (true, true, _) | (false, _, true) => HAlign::Left,
            _ => HAlign::Right,
        };
        text(
            out,
            n,
            at,
            TEXT_SIZE,
            h,
            VAlign::Center,
            angle,
            Role::PinName,
        );
    } else {
        text(
            out,
            n,
            mid + side(GAP),
            TEXT_SIZE,
            HAlign::Center,
            VAlign::Top,
            angle,
            Role::PinName,
        );
    }
}

// ----------------------------------------------------------------- labels

/// A local polygon (x along the label, y down) placed at `at`, turned by `rot`.
fn placed(at: Pt, rot: Rot, local: &[(Nm, Nm)]) -> Vec<P> {
    local
        .iter()
        .map(|(x, y)| pt(at + rot.turn(Pt::new(*x, *y))))
        .collect()
}

/// Text that reads left-to-right or bottom-to-top, starting `from` (local
/// x) along a label turned by `rot`.
/// Net text as a person reads it: the `{slash}` escape KiCad writes in
/// names is drawn as the slash it stands for.
fn shown(text: &str) -> String {
    text.replace("{slash}", "/")
}

fn label_text(out: &mut Vec<Prim>, s: &str, at: Pt, rot: Rot, from: Nm, v: VAlign, role: Role) {
    let flipped = matches!(rot, Rot::R180 | Rot::R270);
    let anchor = at + rot.turn(Pt::new(from, 0));
    let h = if flipped { HAlign::Right } else { HAlign::Left };
    text(
        out,
        s,
        anchor,
        TEXT_SIZE,
        h,
        v,
        readable(rot).degrees(),
        role,
    );
}

fn label(out: &mut Vec<Prim>, l: &Label) {
    let h = TEXT_SIZE;
    match l.kind {
        LabelKind::Local => {
            let up = readable(l.rot).turn(Pt::new(0, -GAP));
            label_text(
                out,
                &shown(&l.text),
                l.at + up,
                l.rot,
                0,
                VAlign::Bottom,
                Role::Label,
            );
        }
        LabelKind::Global => {
            let (hh, m) = (h * 3 / 4, h / 2);
            let len = 2 * hh + 2 * m + measure(&shown(&l.text), h);
            let (start, end) = match l.shape {
                LabelShape::Input => (true, false),
                LabelShape::Output => (false, true),
                LabelShape::Bidirectional | LabelShape::TriState => (true, true),
                LabelShape::Passive => (false, false),
            };
            let mut local = Vec::new();
            if start {
                local.extend([(0, 0), (hh, -hh)]);
            } else {
                local.push((0, -hh));
            }
            if end {
                local.extend([(len - hh, -hh), (len, 0), (len - hh, hh)]);
            } else {
                local.extend([(len, -hh), (len, hh)]);
            }
            local.push(if start { (hh, hh) } else { (0, hh) });
            out.push(Prim::Poly {
                pts: placed(l.at, l.rot, &local),
                w: DEFAULT_LINE_WIDTH,
                fill: Fill::None,
                role: Role::GlobalLabel,
            });
            label_text(
                out,
                &shown(&l.text),
                l.at,
                l.rot,
                hh + m,
                VAlign::Center,
                Role::GlobalLabel,
            );
        }
        LabelKind::Hierarchical => {
            flag(out, l.at, l.rot, l.shape, Role::HierLabel);
            label_text(
                out,
                &shown(&l.text),
                l.at,
                l.rot,
                h + h / 2,
                VAlign::Center,
                Role::HierLabel,
            );
        }
    }
}

/// The small arrow of hierarchical labels and sheet pins.
fn flag(out: &mut Vec<Prim>, at: Pt, rot: Rot, shape: LabelShape, role: Role) {
    let s = TEXT_SIZE;
    let hs = s / 2;
    let local: Vec<(Nm, Nm)> = match shape {
        LabelShape::Input => vec![(0, -hs), (hs, -hs), (s, 0), (hs, hs), (0, hs)],
        LabelShape::Output => vec![(0, 0), (hs, -hs), (s, -hs), (s, hs), (hs, hs)],
        LabelShape::Bidirectional | LabelShape::TriState => {
            vec![(0, 0), (hs, -hs), (s, 0), (hs, hs)]
        }
        LabelShape::Passive => vec![(0, -hs), (s, -hs), (s, hs), (0, hs)],
    };
    out.push(Prim::Poly {
        pts: placed(at, rot, &local),
        w: DEFAULT_LINE_WIDTH,
        fill: Fill::None,
        role,
    });
}

// ----------------------------------------------------------------- sheets

fn sheet_box(out: &mut Vec<Prim>, doc: &Document, b: &SheetSymbol) {
    out.push(Prim::Rect {
        a: pt(b.at),
        b: pt(b.at + b.size),
        w: DEFAULT_LINE_WIDTH,
        fill: Fill::None,
        role: Role::SheetBox,
    });
    let name = match doc.entities.get(&b.child) {
        Some(Entity::Sheet(s)) => s.name.as_str(),
        _ => "?",
    };
    text(
        out,
        name,
        b.at + Pt::new(0, -GAP),
        TEXT_SIZE,
        HAlign::Left,
        VAlign::Bottom,
        0,
        Role::SheetBox,
    );
    for pin in &b.pins {
        // Pins point into the box from the edge they sit on.
        let rot = if pin.at.x == b.at.x {
            Rot::R0
        } else if pin.at.x == b.at.x + b.size.x {
            Rot::R180
        } else if pin.at.y == b.at.y + b.size.y {
            Rot::R90
        } else {
            Rot::R270
        };
        flag(out, pin.at, rot, pin.shape, Role::SheetPin);
        label_text(
            out,
            &shown(&pin.name),
            pin.at,
            rot,
            TEXT_SIZE + TEXT_SIZE / 2,
            VAlign::Center,
            Role::SheetPin,
        );
    }
}

/// Paper outline, border and title block.
fn frame(doc: &Document, sheet: &EntityId) -> Option<Chunk> {
    let Some(Entity::Sheet(s)) = doc.entities.get(sheet) else {
        return None;
    };
    let size = s.frame.size();
    let mut out = vec![
        Prim::Rect {
            a: [0, 0],
            b: pt(size),
            w: DEFAULT_LINE_WIDTH,
            fill: Fill::None,
            role: Role::Frame,
        },
        Prim::Rect {
            a: [FRAME_MARGIN, FRAME_MARGIN],
            b: [size.x - FRAME_MARGIN, size.y - FRAME_MARGIN],
            w: DEFAULT_LINE_WIDTH,
            fill: Fill::None,
            role: Role::Frame,
        },
    ];
    let (w, h) = (mm(110.0), mm(30.0));
    let o = Pt::new(size.x - FRAME_MARGIN - w, size.y - FRAME_MARGIN - h);
    out.push(Prim::Rect {
        a: pt(o),
        b: pt(o + Pt::new(w, h)),
        w: DEFAULT_LINE_WIDTH,
        fill: Fill::None,
        role: Role::Frame,
    });
    for y in [mm(12.0), mm(21.0)] {
        out.push(Prim::Line {
            a: pt(o + Pt::new(0, y)),
            b: pt(o + Pt::new(w, y)),
            w: DEFAULT_LINE_WIDTH,
            role: Role::Frame,
        });
    }
    let pages = doc
        .entities
        .values()
        .filter(|e| matches!(e, Entity::Sheet(_)))
        .count();
    let tb = &s.title_block;
    let small = |out: &mut Vec<Prim>, s: &str, x: f64, y: f64| {
        text(
            out,
            s,
            o + Pt::new(mm(x), mm(y)),
            TEXT_SIZE,
            HAlign::Left,
            VAlign::Bottom,
            0,
            Role::Frame,
        );
    };
    text(
        &mut out,
        &tb.title,
        o + Pt::new(mm(2.0), mm(9.0)),
        TITLE_TEXT_SIZE,
        HAlign::Left,
        VAlign::Bottom,
        0,
        Role::Frame,
    );
    small(&mut out, &format!("Sheet: {}", s.name), 2.0, 17.5);
    small(&mut out, &format!("Page {} / {pages}", s.page), 80.0, 17.5);
    small(&mut out, &format!("Rev: {}", tb.revision), 2.0, 27.0);
    small(&mut out, &format!("Date: {}", tb.date), 30.0, 27.0);
    small(&mut out, &format!("Author: {}", tb.author), 62.0, 27.0);
    Some(Chunk::new(format!("frame:{}", sheet.0), out))
}
