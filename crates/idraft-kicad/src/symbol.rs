//! Symbols from `.kicad_sym` files (KiCad 6–10).
//!
//! Coordinates are as in the file: millimetres, y axis up.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use crate::common::{Fill, Graphic, Property};
use crate::common::{
    at_of, error, fill, flag, hidden, points, property, stroke_width, text_size, version, xy_of,
};
use crate::sexpr::{ParseError, Sexpr, parse};

/// Oldest format accepted (KiCad 6.0).
pub const OLDEST_SYMBOL_VERSION: u32 = 20211014;
/// Newest format this build knows (KiCad 10.0).
pub const NEWEST_KNOWN_SYMBOL_VERSION: u32 = 20251024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Symbol {
    pub name: String,
    /// Name of the symbol this one derives from (same library).
    pub extends: Option<String>,
    pub properties: Vec<Property>,
    pub pin_names_hidden: bool,
    pub pin_numbers_hidden: bool,
    pub pin_name_offset: f64,
    pub in_bom: bool,
    pub on_board: bool,
    pub power: bool,
    pub units: Vec<SymbolUnit>,
}

/// Drawing of one unit in one body style. Unit 0 is shared by every unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SymbolUnit {
    pub unit: u32,
    pub body_style: u32,
    pub graphics: Vec<Graphic>,
    pub pins: Vec<Pin>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Pin {
    /// `input`, `output`, `bidirectional`, `passive`, `power_in`, …
    pub electrical: String,
    /// `line`, `inverted`, `clock`, …
    pub shape: String,
    /// Connection point and direction: `[x, y, angle]`.
    pub at: [f64; 3],
    pub length: f64,
    pub name: String,
    pub number: String,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SymbolFile {
    pub version: u32,
    pub symbols: Vec<Symbol>,
    pub warnings: Vec<String>,
}

impl Symbol {
    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|p| p.key == key)
            .map(|p| p.value.as_str())
    }

    /// Number of units (at least 1).
    pub fn unit_count(&self) -> u32 {
        self.units.iter().map(|u| u.unit).max().unwrap_or(0).max(1)
    }

    pub fn pins(&self) -> impl Iterator<Item = &Pin> {
        self.units.iter().flat_map(|u| u.pins.iter())
    }
}

pub fn parse_symbol_file(text: &str) -> Result<SymbolFile, ParseError> {
    let root = parse(text)?;
    if root.head() != Some("kicad_symbol_lib") {
        return Err(error(&root, "not a KiCad symbol library"));
    }
    let version = version(&root, OLDEST_SYMBOL_VERSION)?;
    let mut warnings = Vec::new();
    if version > NEWEST_KNOWN_SYMBOL_VERSION {
        warnings.push(format!(
            "format version {version} is newer than this IDraft knows ({NEWEST_KNOWN_SYMBOL_VERSION}); some details may be missing"
        ));
    }
    let symbols = root
        .find_all("symbol")
        .map(symbol)
        .collect::<Result<_, _>>()?;
    Ok(SymbolFile {
        version,
        symbols,
        warnings,
    })
}

pub(crate) fn symbol(node: &Sexpr) -> Result<Symbol, ParseError> {
    let name = node
        .str_at(1)
        .ok_or_else(|| error(node, "symbol without a name"))?
        .to_string();
    let pin_names = node.find("pin_names");
    let mut units = Vec::new();
    for sub in node.find_all("symbol") {
        let sub_name = sub
            .str_at(1)
            .ok_or_else(|| error(sub, "unit without a name"))?;
        let (unit, body_style) = unit_suffix(sub_name).ok_or_else(|| {
            error(
                sub,
                format!("unit name `{sub_name}` has no _unit_style suffix"),
            )
        })?;
        units.push(SymbolUnit {
            unit,
            body_style,
            graphics: sub.items().iter().filter_map(graphic).collect(),
            pins: sub.find_all("pin").map(pin).collect(),
        });
    }
    units.sort_by_key(|u| (u.unit, u.body_style));
    Ok(Symbol {
        name,
        extends: node
            .find("extends")
            .and_then(|e| e.str_at(1))
            .map(String::from),
        properties: node
            .find_all("property")
            .map(property)
            .collect::<Result<_, _>>()?,
        pin_names_hidden: pin_names.is_some_and(|p| flag(p, "hide")),
        pin_numbers_hidden: node.find("pin_numbers").is_some_and(|p| flag(p, "hide")),
        pin_name_offset: pin_names
            .and_then(|p| p.find("offset"))
            .and_then(|o| o.f64_at(1))
            .unwrap_or(0.508),
        in_bom: node
            .find("in_bom")
            .is_none_or(|n| n.str_at(1) != Some("no")),
        on_board: node
            .find("on_board")
            .is_none_or(|n| n.str_at(1) != Some("no")),
        power: node.find("power").is_some() || flag(node, "power"),
        units,
    })
}

/// `R_1_2` → unit 1, body style 2.
fn unit_suffix(name: &str) -> Option<(u32, u32)> {
    let mut parts = name.rsplitn(3, '_');
    let style = parts.next()?.parse().ok()?;
    let unit = parts.next()?.parse().ok()?;
    parts.next()?;
    Some((unit, style))
}

fn graphic(node: &Sexpr) -> Option<Graphic> {
    let stroke = stroke_width(node);
    let fill = fill(node);
    Some(match node.head()? {
        "rectangle" => Graphic::Rectangle {
            start: xy_of(node, "start")?,
            end: xy_of(node, "end")?,
            stroke,
            fill,
        },
        "circle" => Graphic::Circle {
            center: xy_of(node, "center")?,
            radius: node.find("radius")?.f64_at(1)?,
            stroke,
            fill,
        },
        "arc" => Graphic::Arc {
            start: xy_of(node, "start")?,
            mid: xy_of(node, "mid")?,
            end: xy_of(node, "end")?,
            stroke,
            fill,
        },
        "polyline" => Graphic::Polyline {
            points: points(node),
            stroke,
            fill,
        },
        "bezier" => Graphic::Bezier {
            points: points(node),
            stroke,
            fill,
        },
        "text" => Graphic::Text {
            text: node.str_at(1)?.to_string(),
            at: at_of(node)?,
            size: text_size(node),
            hidden: hidden(node),
        },
        "text_box" => {
            // KiCad 7: (start)(end); KiCad 8+: (at x y angle)(size w h), y up.
            let (start, end) = match (xy_of(node, "start"), xy_of(node, "end")) {
                (Some(s), Some(e)) => (s, e),
                _ => {
                    let at = at_of(node)?;
                    let size = xy_of(node, "size")?;
                    ([at[0], at[1]], [at[0] + size[0], at[1] - size[1]])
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

fn pin(node: &Sexpr) -> Pin {
    let text_of = |head: &str| {
        node.find(head)
            .and_then(|n| n.str_at(1))
            .unwrap_or_default()
            .to_string()
    };
    Pin {
        electrical: node.str_at(1).unwrap_or("unspecified").to_string(),
        shape: node.str_at(2).unwrap_or("line").to_string(),
        at: at_of(node).unwrap_or([0.0; 3]),
        length: node.find("length").and_then(|l| l.f64_at(1)).unwrap_or(0.0),
        name: text_of("name"),
        number: text_of("number"),
        hidden: flag(node, "hide"),
    }
}

/// Fills derived symbols (`extends`) from their parents in the same file or
/// library: units and pin settings come from the parent; properties the child
/// does not set are inherited. Returns the names whose parent is missing.
pub fn resolve_extends(symbols: &mut [Symbol]) -> Vec<String> {
    let mut missing = Vec::new();
    for i in 0..symbols.len() {
        let Some(parent_name) = symbols[i].extends.clone() else {
            continue;
        };
        // Follow chains (a child of a child), guarding against loops.
        let mut parent = symbols.iter().position(|s| s.name == parent_name);
        let mut hops = 0;
        while let Some(p) = parent {
            match &symbols[p].extends {
                Some(next) if hops < 16 => {
                    hops += 1;
                    parent = symbols.iter().position(|s| &s.name == next);
                }
                _ => break,
            }
        }
        let Some(p) = parent else {
            missing.push(symbols[i].name.clone());
            continue;
        };
        let base = symbols[p].clone();
        let child = &mut symbols[i];
        child.units = base.units;
        child.pin_names_hidden = base.pin_names_hidden;
        child.pin_numbers_hidden = base.pin_numbers_hidden;
        child.pin_name_offset = base.pin_name_offset;
        child.power = child.power || base.power;
        for prop in base.properties {
            if child.property(&prop.key).is_none() {
                child.properties.push(prop);
            }
        }
    }
    missing
}
