//! Footprints from `.kicad_mod` files (KiCad 6–10).
//!
//! Coordinates are as in the file: millimetres, y axis down.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{
    Fill, Graphic, Property, at_of, error, fill, flag, hidden, points, property, stroke_width,
    text_size, version, xy, xy_of,
};
use crate::sexpr::{ParseError, Sexpr, parse};

/// Oldest format accepted (KiCad 6.0).
pub const OLDEST_FOOTPRINT_VERSION: u32 = 20211014;
/// Newest format this build knows (KiCad 10.0).
pub const NEWEST_KNOWN_FOOTPRINT_VERSION: u32 = 20260206;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Footprint {
    pub name: String,
    pub description: String,
    pub tags: String,
    /// `smd`, `through_hole`, `exclude_from_bom`, …
    pub attributes: Vec<String>,
    pub properties: Vec<Property>,
    pub pads: Vec<Pad>,
    pub graphics: Vec<FpGraphic>,
    pub models: Vec<Model3d>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Pad {
    pub number: String,
    pub kind: PadKind,
    pub shape: PadShape,
    /// `[x, y, angle]`.
    pub at: [f64; 3],
    pub size: [f64; 2],
    pub drill: Option<Drill>,
    pub layers: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PadKind {
    Smd,
    ThruHole,
    NpThruHole,
    Connect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PadShape {
    Rect,
    /// Rounded rectangle; `ratio` = corner radius / shorter side.
    RoundRect {
        ratio: f64,
    },
    Circle,
    Oval,
    Trapezoid,
    /// Rectangle with cut corners; `ratio` = chamfer / shorter side.
    Chamfered {
        ratio: f64,
    },
    /// Shape made of primitives, relative to the pad position.
    Custom {
        primitives: Vec<Graphic>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Drill {
    pub diameter: f64,
    /// Width and height of an oval (slot) drill.
    pub oval: Option<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FpGraphic {
    pub layer: String,
    pub shape: Graphic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Model3d {
    /// As written, e.g. `${KICAD10_3DMODEL_DIR}/Resistor_SMD.3dshapes/R_0603_1608Metric.step`.
    pub path: String,
    pub offset: [f64; 3],
    pub scale: [f64; 3],
    pub rotate: [f64; 3],
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FootprintFile {
    pub version: u32,
    pub footprint: Footprint,
    pub warnings: Vec<String>,
}

impl Footprint {
    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|p| p.key == key)
            .map(|p| p.value.as_str())
    }
}

pub fn parse_footprint_file(text: &str) -> Result<FootprintFile, ParseError> {
    let root = parse(text)?;
    if !matches!(root.head(), Some("footprint" | "module")) {
        return Err(error(&root, "not a KiCad footprint"));
    }
    let name = match root.items().get(1) {
        Some(Sexpr::Str(s, _)) | Some(Sexpr::Atom(s, _)) => s.clone(),
        _ => return Err(error(&root, "footprint without a name")),
    };
    let version = version(&root, OLDEST_FOOTPRINT_VERSION)?;
    let mut warnings = Vec::new();
    if version > NEWEST_KNOWN_FOOTPRINT_VERSION {
        warnings.push(format!(
            "format version {version} is newer than this IDraft knows ({NEWEST_KNOWN_FOOTPRINT_VERSION}); some details may be missing"
        ));
    }
    let text_of = |head: &str| {
        root.find(head)
            .and_then(|n| n.str_at(1))
            .unwrap_or_default()
            .to_string()
    };
    let footprint = Footprint {
        name,
        description: text_of("descr"),
        tags: text_of("tags"),
        attributes: root
            .find("attr")
            .map(|a| {
                a.items()[1..]
                    .iter()
                    .filter_map(Sexpr::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default(),
        properties: root
            .find_all("property")
            .map(property)
            .collect::<Result<_, _>>()?,
        pads: root.find_all("pad").map(pad).collect::<Result<_, _>>()?,
        graphics: root
            .items()
            .iter()
            .filter_map(|n| {
                let shape = graphic(n)?;
                let layer = n.find("layer").and_then(|l| l.str_at(1))?.to_string();
                Some(FpGraphic { layer, shape })
            })
            .collect(),
        models: root.find_all("model").filter_map(model).collect(),
    };
    Ok(FootprintFile {
        version,
        footprint,
        warnings,
    })
}

/// `fp_*` items of a footprint and `gr_*` primitives of a custom pad.
fn graphic(node: &Sexpr) -> Option<Graphic> {
    let head = node.head()?;
    let kind = head
        .strip_prefix("fp_")
        .or_else(|| head.strip_prefix("gr_"))?;
    let stroke = stroke_width(node);
    let fill = fill(node);
    Some(match kind {
        "line" => Graphic::Polyline {
            points: vec![xy_of(node, "start")?, xy_of(node, "end")?],
            stroke,
            fill: Fill::None,
        },
        "rect" => Graphic::Rectangle {
            start: xy_of(node, "start")?,
            end: xy_of(node, "end")?,
            stroke,
            fill,
        },
        "circle" => {
            let center = xy_of(node, "center")?;
            let end = xy_of(node, "end")?;
            Graphic::Circle {
                center,
                radius: (end[0] - center[0]).hypot(end[1] - center[1]),
                stroke,
                fill,
            }
        }
        "arc" => Graphic::Arc {
            start: xy_of(node, "start")?,
            mid: xy_of(node, "mid")?,
            end: xy_of(node, "end")?,
            stroke,
            fill: Fill::None,
        },
        "poly" => Graphic::Polyline {
            points: points(node),
            stroke,
            fill,
        },
        "curve" => Graphic::Bezier {
            points: points(node),
            stroke,
            fill: Fill::None,
        },
        "text" => {
            // fp_text <reference|value|user> "text"; gr_text "text".
            let text = if head == "fp_text" {
                node.str_at(2)
            } else {
                node.str_at(1)
            }?;
            Graphic::Text {
                text: text.to_string(),
                at: at_of(node).unwrap_or([0.0; 3]),
                size: text_size(node),
                hidden: hidden(node),
            }
        }
        "text_box" => {
            let (start, end) = match (xy_of(node, "start"), xy_of(node, "end")) {
                (Some(s), Some(e)) => (s, e),
                _ => {
                    let at = at_of(node)?;
                    let size = xy_of(node, "size")?;
                    ([at[0], at[1]], [at[0] + size[0], at[1] + size[1]])
                }
            };
            Graphic::TextBox {
                text: node.str_at(1)?.to_string(),
                start,
                end,
                size: text_size(node),
                stroke,
                fill,
            }
        }
        _ => return None,
    })
}

fn pad(node: &Sexpr) -> Result<Pad, ParseError> {
    let kind = match node.str_at(2) {
        Some("smd") => PadKind::Smd,
        Some("thru_hole") => PadKind::ThruHole,
        Some("np_thru_hole") => PadKind::NpThruHole,
        Some("connect") => PadKind::Connect,
        other => return Err(error(node, format!("unknown pad type {other:?}"))),
    };
    let ratio = |head: &str| node.find(head).and_then(|r| r.f64_at(1));
    let shape = if node.find("chamfer").is_some() && ratio("chamfer_ratio").is_some_and(|r| r > 0.0)
    {
        PadShape::Chamfered {
            ratio: ratio("chamfer_ratio").unwrap_or(0.0),
        }
    } else {
        match node.str_at(3) {
            Some("rect") => PadShape::Rect,
            Some("roundrect") => PadShape::RoundRect {
                ratio: ratio("roundrect_rratio").unwrap_or(0.25),
            },
            Some("circle") => PadShape::Circle,
            Some("oval") => PadShape::Oval,
            Some("trapezoid") => PadShape::Trapezoid,
            Some("custom") => PadShape::Custom {
                primitives: node
                    .find("primitives")
                    .map(|p| p.items().iter().filter_map(graphic).collect())
                    .unwrap_or_default(),
            },
            other => return Err(error(node, format!("unknown pad shape {other:?}"))),
        }
    };
    let drill = node.find("drill").and_then(|d| {
        if d.str_at(1) == Some("oval") {
            let (w, h) = (d.f64_at(2)?, d.f64_at(3).or(d.f64_at(2))?);
            Some(Drill {
                diameter: w.min(h),
                oval: Some([w, h]),
            })
        } else {
            Some(Drill {
                diameter: d.f64_at(1)?,
                oval: None,
            })
        }
    });
    Ok(Pad {
        number: node.str_at(1).unwrap_or_default().to_string(),
        kind,
        shape,
        at: at_of(node).unwrap_or([0.0; 3]),
        size: node.find("size").and_then(xy).unwrap_or([0.0; 2]),
        drill,
        layers: node
            .find("layers")
            .map(|l| {
                l.items()[1..]
                    .iter()
                    .filter_map(Sexpr::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default(),
    })
}

fn model(node: &Sexpr) -> Option<Model3d> {
    let xyz = |head: &str, default: [f64; 3]| {
        node.find(head)
            .and_then(|n| n.find("xyz"))
            .and_then(|x| Some([x.f64_at(1)?, x.f64_at(2)?, x.f64_at(3)?]))
            .unwrap_or(default)
    };
    Some(Model3d {
        path: node.str_at(1)?.to_string(),
        offset: xyz("offset", [0.0; 3]),
        scale: xyz("scale", [1.0; 3]),
        rotate: xyz("rotate", [0.0; 3]),
        hidden: flag(node, "hide"),
    })
}
