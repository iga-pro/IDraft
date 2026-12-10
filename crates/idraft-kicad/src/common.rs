//! Pieces shared by symbol and footprint files.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::sexpr::{ParseError, Sexpr};

/// A `(property "Key" "Value" …)` of a symbol or footprint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Property {
    pub key: String,
    pub value: String,
    /// `[x, y, angle]` in the file's coordinates.
    pub at: Option<[f64; 3]>,
    pub hidden: bool,
    /// Letter height, millimetres (1.27 when the file gives none).
    #[serde(default = "default_text_size")]
    pub size: f64,
    /// `left` or `right` from `(justify …)`; centred when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justify: Option<String>,
}

fn default_text_size() -> f64 {
    1.27
}

/// The horizontal part of `(effects (justify …))`: `left` or `right`.
pub(crate) fn h_justify(node: &Sexpr) -> Option<String> {
    let j = node.find("effects")?.find("justify")?;
    j.items().iter().find_map(|i| match i {
        Sexpr::Atom(a, _) if a == "left" || a == "right" => Some(a.clone()),
        _ => None,
    })
}

/// How a closed shape is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    None,
    /// Filled with the outline colour.
    Outline,
    /// Filled with the body background colour.
    Background,
    /// Filled with an explicit colour.
    Color,
}

/// A drawing primitive, in the file's coordinates (millimetres).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Graphic {
    Rectangle {
        start: [f64; 2],
        end: [f64; 2],
        stroke: f64,
        fill: Fill,
    },
    Circle {
        center: [f64; 2],
        radius: f64,
        stroke: f64,
        fill: Fill,
    },
    Arc {
        start: [f64; 2],
        mid: [f64; 2],
        end: [f64; 2],
        stroke: f64,
        fill: Fill,
    },
    Polyline {
        points: Vec<[f64; 2]>,
        stroke: f64,
        fill: Fill,
    },
    Bezier {
        points: Vec<[f64; 2]>,
        stroke: f64,
        fill: Fill,
    },
    Text {
        text: String,
        at: [f64; 3],
        size: f64,
        hidden: bool,
    },
    TextBox {
        text: String,
        start: [f64; 2],
        end: [f64; 2],
        size: f64,
        stroke: f64,
        fill: Fill,
    },
}

pub(crate) fn error(node: &Sexpr, message: impl Into<String>) -> ParseError {
    ParseError {
        pos: node.pos(),
        message: message.into(),
    }
}

/// `(xy x y)` / `(start x y)` / `(center x y)` → `[x, y]`.
pub(crate) fn xy(node: &Sexpr) -> Option<[f64; 2]> {
    Some([node.f64_at(1)?, node.f64_at(2)?])
}

/// `xy` of the child list `head`.
pub(crate) fn xy_of(node: &Sexpr, head: &str) -> Option<[f64; 2]> {
    node.find(head).and_then(xy)
}

/// `(at x y [angle])` → `[x, y, angle]`.
pub(crate) fn at_of(node: &Sexpr) -> Option<[f64; 3]> {
    let at = node.find("at")?;
    Some([at.f64_at(1)?, at.f64_at(2)?, at.f64_at(3).unwrap_or(0.0)])
}

/// Every `(xy …)` inside `(pts …)`.
pub(crate) fn points(node: &Sexpr) -> Vec<[f64; 2]> {
    node.find("pts")
        .map(|pts| pts.find_all("xy").filter_map(xy).collect())
        .unwrap_or_default()
}

pub(crate) fn stroke_width(node: &Sexpr) -> f64 {
    node.find("stroke")
        .and_then(|s| s.find("width"))
        .and_then(|w| w.f64_at(1))
        // KiCad 6 footprints write `(width w)` directly.
        .or_else(|| node.find("width").and_then(|w| w.f64_at(1)))
        .unwrap_or(0.0)
}

pub(crate) fn fill(node: &Sexpr) -> Fill {
    let Some(f) = node.find("fill") else {
        return Fill::None;
    };
    // Symbols: `(fill (type background))`; footprints: `(fill yes)` / `(fill solid)`.
    let kind = f
        .find("type")
        .and_then(|t| t.str_at(1))
        .or_else(|| f.str_at(1))
        .unwrap_or("none");
    match kind {
        "outline" | "yes" | "solid" => Fill::Outline,
        "background" => Fill::Background,
        "color" => Fill::Color,
        _ => Fill::None,
    }
}

/// `(yes)`-style flag: `(name yes)`, `(name)` and bare `name` all mean true.
pub(crate) fn flag(node: &Sexpr, name: &str) -> bool {
    node.items().iter().any(|i| match i {
        Sexpr::Atom(a, _) => a == name,
        Sexpr::List(..) if i.head() == Some(name) => i.str_at(1).is_none_or(|v| v == "yes"),
        _ => false,
    })
}

/// Hidden by `(hide yes)`, a bare `hide`, or either form inside `(effects …)`.
pub(crate) fn hidden(node: &Sexpr) -> bool {
    flag(node, "hide") || node.find("effects").is_some_and(|e| flag(e, "hide"))
}

pub(crate) fn text_size(node: &Sexpr) -> f64 {
    node.find("effects")
        .and_then(|e| e.find("font"))
        .and_then(|f| f.find("size"))
        .and_then(|s| s.f64_at(1))
        .unwrap_or(1.27)
}

pub(crate) fn property(node: &Sexpr) -> Result<Property, ParseError> {
    let key = node
        .str_at(1)
        .ok_or_else(|| error(node, "property without a name"))?;
    Ok(Property {
        key: key.to_string(),
        value: node.str_at(2).unwrap_or_default().to_string(),
        at: at_of(node),
        hidden: hidden(node),
        size: text_size(node),
        justify: h_justify(node),
    })
}

/// The file's `(version N)`; files before KiCad 6 are refused.
pub(crate) fn version(root: &Sexpr, oldest: u32) -> Result<u32, ParseError> {
    let v = root
        .find("version")
        .and_then(|v| v.f64_at(1))
        .ok_or_else(|| error(root, "the file has no format version"))? as u32;
    if v < oldest {
        return Err(error(
            root,
            format!(
                "format version {v} is older than KiCad 6; open and save the file in KiCad 6 or newer"
            ),
        ));
    }
    Ok(v)
}
