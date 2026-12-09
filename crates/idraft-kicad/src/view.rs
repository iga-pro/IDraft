//! Flat preview geometry for symbols and footprints.
//!
//! Millimetres, **y axis down** (SVG convention). Angles are degrees,
//! counter-clockwise as seen on screen.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{Fill, Graphic};
use crate::footprint::{Footprint, PadShape};
use crate::symbol::Symbol;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct View {
    /// `[min_x, min_y, max_x, max_y]`; all zero for an empty view.
    pub bbox: [f64; 4],
    pub items: Vec<ViewItem>,
}

/// One drawn primitive. `role` is `body`, `pin` or `text` for symbols and
/// the KiCad layer (`F.Cu`, `F.SilkS`, …) for footprints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ViewItem {
    Line {
        a: [f64; 2],
        b: [f64; 2],
        width: f64,
        role: String,
    },
    Rect {
        a: [f64; 2],
        b: [f64; 2],
        width: f64,
        fill: Fill,
        role: String,
    },
    Circle {
        center: [f64; 2],
        radius: f64,
        width: f64,
        fill: Fill,
        role: String,
    },
    Arc {
        start: [f64; 2],
        mid: [f64; 2],
        end: [f64; 2],
        width: f64,
        role: String,
    },
    Poly {
        points: Vec<[f64; 2]>,
        width: f64,
        fill: Fill,
        role: String,
    },
    Text {
        at: [f64; 2],
        text: String,
        size: f64,
        angle: f64,
        role: String,
    },
    /// A symbol pin: `a` is the connection point, `b` the end at the body.
    Pin {
        a: [f64; 2],
        b: [f64; 2],
        number: String,
        name: String,
        /// False when the symbol hides pin numbers.
        number_visible: bool,
        /// False when the symbol hides pin names or the name is empty / `~`.
        name_visible: bool,
        role: String,
    },
    Pad {
        at: [f64; 2],
        size: [f64; 2],
        angle: f64,
        /// `rect`, `roundrect`, `circle`, `oval`, `trapezoid`, `chamfered`, `custom`.
        shape: String,
        number: String,
        drill: Option<f64>,
        role: String,
    },
}

const BEZIER_SEGMENTS: usize = 16;

/// The drawing of one unit and body style, with the parts shared by all
/// units (unit 0) and all styles (style 0).
pub fn symbol_view(sym: &Symbol, unit: u32, body_style: u32) -> View {
    // KiCad files are y-up; the view is y-down.
    let f = |p: [f64; 2]| [p[0], -p[1]];
    let mut items = Vec::new();
    for u in sym.units.iter().filter(|u| {
        (u.unit == 0 || u.unit == unit) && (u.body_style == 0 || u.body_style == body_style)
    }) {
        for g in &u.graphics {
            push_graphic(&mut items, g, "body", &f, true);
        }
        for p in u.pins.iter().filter(|p| !p.hidden) {
            let rad = p.at[2].to_radians();
            let a = [p.at[0], p.at[1]];
            let b = [a[0] + p.length * rad.cos(), a[1] + p.length * rad.sin()];
            items.push(ViewItem::Pin {
                a: f(a),
                b: f(b),
                number: p.number.clone(),
                name: p.name.clone(),
                number_visible: !sym.pin_numbers_hidden,
                name_visible: !sym.pin_names_hidden && !p.name.is_empty() && p.name != "~",
                role: "pin".into(),
            });
        }
    }
    for prop in &sym.properties {
        if prop.hidden || !matches!(prop.key.as_str(), "Reference" | "Value") {
            continue;
        }
        if let Some(at) = prop.at {
            items.push(ViewItem::Text {
                at: f([at[0], at[1]]),
                text: prop.value.clone(),
                size: 1.27,
                angle: at[2],
                role: "text".into(),
            });
        }
    }
    finish(items)
}

/// The footprint as seen from the top, every layer.
pub fn footprint_view(fp: &Footprint) -> View {
    let id = |p: [f64; 2]| p;
    let mut items = Vec::new();
    for g in &fp.graphics {
        let shape = match &g.shape {
            Graphic::Text {
                text,
                at,
                size,
                hidden,
            } => Graphic::Text {
                text: substitute(fp, text),
                at: *at,
                size: *size,
                hidden: *hidden,
            },
            other => other.clone(),
        };
        push_graphic(&mut items, &shape, &g.layer, &id, false);
    }
    for pad in &fp.pads {
        let role = pad
            .layers
            .iter()
            .find(|l| l.ends_with(".Cu"))
            .or(pad.layers.first())
            .map(|l| {
                if l == "*.Cu" {
                    "F.Cu".to_string()
                } else {
                    l.clone()
                }
            })
            .unwrap_or_else(|| "F.Cu".into());
        let shape = match &pad.shape {
            PadShape::Rect => "rect",
            PadShape::RoundRect { .. } => "roundrect",
            PadShape::Circle => "circle",
            PadShape::Oval => "oval",
            PadShape::Trapezoid => "trapezoid",
            PadShape::Chamfered { .. } => "chamfered",
            PadShape::Custom { primitives } => {
                let (cx, cy, rad) = (pad.at[0], pad.at[1], -pad.at[2].to_radians());
                let place = move |p: [f64; 2]| {
                    let (s, c) = rad.sin_cos();
                    [cx + p[0] * c - p[1] * s, cy + p[0] * s + p[1] * c]
                };
                for g in primitives {
                    push_graphic(&mut items, g, &role, &place, false);
                }
                "custom"
            }
        };
        items.push(ViewItem::Pad {
            at: [pad.at[0], pad.at[1]],
            size: pad.size,
            angle: pad.at[2],
            shape: shape.into(),
            number: pad.number.clone(),
            drill: pad.drill.as_ref().map(|d| d.diameter),
            role,
        });
    }
    for prop in &fp.properties {
        if prop.hidden || !matches!(prop.key.as_str(), "Reference" | "Value") {
            continue;
        }
        if let Some(at) = prop.at {
            items.push(ViewItem::Text {
                at: [at[0], at[1]],
                text: prop.value.clone(),
                size: 1.0,
                angle: at[2],
                role: if prop.key == "Reference" {
                    "F.SilkS"
                } else {
                    "F.Fab"
                }
                .into(),
            });
        }
    }
    finish(items)
}

fn substitute(fp: &Footprint, text: &str) -> String {
    text.replace("${REFERENCE}", "REF**")
        .replace("${VALUE}", fp.property("Value").unwrap_or(&fp.name))
}

fn push_graphic(
    items: &mut Vec<ViewItem>,
    g: &Graphic,
    role: &str,
    f: &dyn Fn([f64; 2]) -> [f64; 2],
    y_up: bool,
) {
    let role = role.to_string();
    let text_role = if y_up {
        "text".to_string()
    } else {
        role.clone()
    };
    match g {
        Graphic::Rectangle {
            start,
            end,
            stroke,
            fill,
        } => items.push(ViewItem::Rect {
            a: f(*start),
            b: f(*end),
            width: *stroke,
            fill: *fill,
            role,
        }),
        Graphic::Circle {
            center,
            radius,
            stroke,
            fill,
        } => items.push(ViewItem::Circle {
            center: f(*center),
            radius: *radius,
            width: *stroke,
            fill: *fill,
            role,
        }),
        Graphic::Arc {
            start,
            mid,
            end,
            stroke,
            ..
        } => items.push(ViewItem::Arc {
            start: f(*start),
            mid: f(*mid),
            end: f(*end),
            width: *stroke,
            role,
        }),
        Graphic::Polyline {
            points,
            stroke,
            fill,
        } => items.push(ViewItem::Poly {
            points: points.iter().map(|p| f(*p)).collect(),
            width: *stroke,
            fill: *fill,
            role,
        }),
        Graphic::Bezier {
            points,
            stroke,
            fill,
        } => items.push(ViewItem::Poly {
            points: sample_bezier(points).into_iter().map(f).collect(),
            width: *stroke,
            fill: *fill,
            role,
        }),
        Graphic::Text {
            text,
            at,
            size,
            hidden,
        } => {
            if !hidden {
                items.push(ViewItem::Text {
                    at: f([at[0], at[1]]),
                    text: text.clone(),
                    size: *size,
                    angle: at[2],
                    role: text_role,
                });
            }
        }
        Graphic::TextBox {
            text,
            start,
            end,
            size,
            stroke,
            fill,
        } => {
            let (a, b) = (f(*start), f(*end));
            items.push(ViewItem::Rect {
                a,
                b,
                width: *stroke,
                fill: *fill,
                role,
            });
            items.push(ViewItem::Text {
                at: [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
                text: text.clone(),
                size: *size,
                angle: 0.0,
                role: text_role,
            });
        }
    }
}

/// Cubic Bézier (4 points) as a polyline; other point counts stay as they are.
fn sample_bezier(p: &[[f64; 2]]) -> Vec<[f64; 2]> {
    if p.len() != 4 {
        return p.to_vec();
    }
    (0..=BEZIER_SEGMENTS)
        .map(|i| {
            let t = i as f64 / BEZIER_SEGMENTS as f64;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            [
                (0..4).map(|k| w[k] * p[k][0]).sum(),
                (0..4).map(|k| w[k] * p[k][1]).sum(),
            ]
        })
        .collect()
}

fn finish(items: Vec<ViewItem>) -> View {
    let mut b = Bounds::default();
    for item in &items {
        match item {
            ViewItem::Line { a, b: e, .. } | ViewItem::Pin { a, b: e, .. } => {
                b.add(*a);
                b.add(*e);
            }
            ViewItem::Rect { a, b: e, .. } => {
                b.add(*a);
                b.add(*e);
            }
            ViewItem::Circle { center, radius, .. } => {
                b.add([center[0] - radius, center[1] - radius]);
                b.add([center[0] + radius, center[1] + radius]);
            }
            ViewItem::Arc {
                start, mid, end, ..
            } => {
                b.add(*start);
                b.add(*mid);
                b.add(*end);
            }
            ViewItem::Poly { points, .. } => points.iter().for_each(|p| b.add(*p)),
            ViewItem::Text { at, .. } => b.add(*at),
            ViewItem::Pad {
                at, size, angle, ..
            } => {
                let (s, c) = (-angle.to_radians()).sin_cos();
                for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let (x, y) = (dx * size[0] / 2.0, dy * size[1] / 2.0);
                    b.add([at[0] + x * c - y * s, at[1] + x * s + y * c]);
                }
            }
        }
    }
    View {
        bbox: b.get(),
        items,
    }
}

#[derive(Default)]
struct Bounds(Option<[f64; 4]>);

impl Bounds {
    fn add(&mut self, p: [f64; 2]) {
        let r = self.0.get_or_insert([p[0], p[1], p[0], p[1]]);
        r[0] = r[0].min(p[0]);
        r[1] = r[1].min(p[1]);
        r[2] = r[2].max(p[0]);
        r[3] = r[3].max(p[1]);
    }

    fn get(&self) -> [f64; 4] {
        self.0.unwrap_or([0.0; 4])
    }
}
