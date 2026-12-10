//! Schematic sheets from `.kicad_sch` files (KiCad 6–10).
//!
//! Coordinates are as in the file: millimetres, y axis down. One file is
//! one sheet; following `(sheet …)` to other files is the caller's job.

use std::collections::BTreeMap;

use crate::common::{at_of, error, points, property, text_size, version, xy, xy_of};
use crate::sexpr::{ParseError, Sexpr, parse};
use crate::symbol::{Property, Symbol, symbol};

/// Oldest format accepted (KiCad 6.0).
pub const OLDEST_SCHEMATIC_VERSION: u32 = 20211123;
/// Newest format this build knows (KiCad 10.0).
pub const NEWEST_KNOWN_SCHEMATIC_VERSION: u32 = 20260306;
/// From this version on a lone `~` is literal text; before, it meant empty.
const TILDE_IS_TEXT_SINCE: u32 = 20250318;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SchFile {
    pub version: u32,
    pub uuid: Option<String>,
    /// `A4`, `A3`, `USLetter`, `User`, …
    pub paper: String,
    pub title_block: SchTitleBlock,
    /// Copies of the library symbols the sheet uses, named `Library:Name`.
    pub lib_symbols: Vec<Symbol>,
    /// Names of lib symbols marked `(power local)` (KiCad 10).
    pub local_power: Vec<String>,
    pub symbols: Vec<SchSymbol>,
    pub wires: Vec<[[f64; 2]; 2]>,
    pub buses: Vec<[[f64; 2]; 2]>,
    pub bus_entries: Vec<SchBusEntry>,
    pub junctions: Vec<[f64; 2]>,
    pub no_connects: Vec<[f64; 2]>,
    pub labels: Vec<SchLabel>,
    pub texts: Vec<SchText>,
    pub sheets: Vec<SchSheet>,
    /// KiCad 6 keeps every symbol's reference in the root file.
    pub symbol_instances: Vec<SchInstance>,
    /// Page numbers of sheets, kept in the root file.
    pub sheet_instances: Vec<SchPage>,
    /// `(bus_alias "NAME" (members …))`: name → members.
    pub bus_aliases: Vec<(String, Vec<String>)>,
    /// Items this reader understands but IDraft does not import, by kind.
    pub skipped: Vec<SkippedItems>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SchTitleBlock {
    pub title: String,
    pub date: String,
    pub rev: String,
    pub company: String,
}

/// A placed symbol.
#[derive(Debug, Clone, PartialEq)]
pub struct SchSymbol {
    pub lib_id: String,
    /// Name of the entry in `lib_symbols` when it differs from `lib_id`.
    pub lib_name: Option<String>,
    /// `[x, y, angle]`.
    pub at: [f64; 3],
    /// `x` or `y`.
    pub mirror: Option<String>,
    pub unit: u32,
    pub body_style: u32,
    pub uuid: Option<String>,
    pub in_bom: bool,
    pub on_board: bool,
    pub properties: Vec<Property>,
    /// References per sheet path (KiCad 7+).
    pub instances: Vec<SchInstance>,
}

impl SchSymbol {
    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|p| p.key == key)
            .map(|p| p.value.as_str())
    }
}

/// The reference a symbol has on one sheet path.
#[derive(Debug, Clone, PartialEq)]
pub struct SchInstance {
    pub path: String,
    pub reference: String,
    pub unit: Option<u32>,
}

/// The page number of a sheet path.
#[derive(Debug, Clone, PartialEq)]
pub struct SchPage {
    pub path: String,
    pub page: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SchBusEntry {
    pub at: [f64; 2],
    pub size: [f64; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchLabelKind {
    Local,
    Global,
    Hierarchical,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SchLabel {
    pub kind: SchLabelKind,
    pub text: String,
    pub at: [f64; 3],
    /// `input`, `output`, `bidirectional`, `tri_state`, `passive`; empty for
    /// local labels.
    pub shape: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SchText {
    pub text: String,
    pub at: [f64; 3],
    /// Letter height, millimetres.
    pub size: f64,
}

/// The box of a child sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct SchSheet {
    pub uuid: Option<String>,
    /// Top-left corner.
    pub at: [f64; 2],
    pub size: [f64; 2],
    pub name: String,
    /// The child's file, as written (may use `\`).
    pub file: String,
    pub pins: Vec<SchSheetPin>,
    /// Page numbers per parent path (KiCad 7+).
    pub instances: Vec<SchPage>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SchSheetPin {
    pub name: String,
    pub shape: String,
    pub at: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedItems {
    pub kind: String,
    pub count: usize,
}

pub fn parse_schematic(text: &str) -> Result<SchFile, ParseError> {
    let root = parse(text)?;
    if root.head() != Some("kicad_sch") {
        return Err(error(&root, "not a KiCad schematic"));
    }
    let version = version(&root, OLDEST_SCHEMATIC_VERSION)?;
    let mut f = SchFile {
        version,
        ..SchFile::default()
    };
    if version > NEWEST_KNOWN_SCHEMATIC_VERSION {
        f.warnings.push(format!(
            "format version {version} is newer than this IDraft knows ({NEWEST_KNOWN_SCHEMATIC_VERSION}); some details may be missing"
        ));
    }
    let tilde_empty = version < TILDE_IS_TEXT_SINCE;
    let mut skipped: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    for item in root.items().iter().skip(1) {
        let Some(head) = item.head() else { continue };
        match head {
            "version" | "generator" | "generator_version" | "page" | "embedded_fonts" | "group" => {
            }
            "uuid" => f.uuid = item.str_at(1).map(String::from),
            "paper" => f.paper = item.str_at(1).unwrap_or("A4").to_string(),
            "title_block" => f.title_block = title_block(item),
            "lib_symbols" => {
                for s in item.find_all("symbol") {
                    let sym = symbol(s)?;
                    let local = s
                        .find("power")
                        .and_then(|p| p.str_at(1))
                        .is_some_and(|k| k == "local");
                    if local {
                        f.local_power.push(sym.name.clone());
                    }
                    f.lib_symbols.push(sym);
                }
            }
            "symbol" => f.symbols.push(placed_symbol(item, tilde_empty)?),
            "wire" => f.wires.push(segment(item)?),
            "bus" => f.buses.push(segment(item)?),
            "bus_entry" => f.bus_entries.push(SchBusEntry {
                at: at2(item)?,
                size: xy_of(item, "size").ok_or_else(|| error(item, "bus entry without size"))?,
            }),
            "junction" => f.junctions.push(at2(item)?),
            "no_connect" => f.no_connects.push(at2(item)?),
            "label" => f.labels.push(label(item, SchLabelKind::Local)?),
            "global_label" => f.labels.push(label(item, SchLabelKind::Global)?),
            "hierarchical_label" => f.labels.push(label(item, SchLabelKind::Hierarchical)?),
            "text" => f.texts.push(SchText {
                text: item.str_at(1).unwrap_or_default().to_string(),
                at: at_of(item).ok_or_else(|| error(item, "text without a position"))?,
                size: text_size(item),
            }),
            "sheet" => f.sheets.push(sheet(item)?),
            "symbol_instances" => {
                f.symbol_instances = item.find_all("path").map(instance).collect();
            }
            "sheet_instances" => f.sheet_instances = item.find_all("path").map(page).collect(),
            "bus_alias" => f.bus_aliases.push((
                item.str_at(1).unwrap_or_default().to_string(),
                item.find("members")
                    .map(|m| {
                        m.items()
                            .iter()
                            .skip(1)
                            .filter_map(Sexpr::as_str)
                            .map(String::from)
                            .collect()
                    })
                    .unwrap_or_default(),
            )),
            "image" | "table" | "text_box" | "rule_area" | "embedded_files" => {
                *skipped.entry(head).or_default() += 1;
            }
            "directive_label" | "netclass_flag" => {
                *skipped.entry("directive_label").or_default() += 1;
            }
            "polyline" | "arc" | "circle" | "rectangle" | "bezier" => {
                *skipped.entry("graphic").or_default() += 1;
            }
            other => *unknown.entry(other.to_string()).or_default() += 1,
        }
    }
    f.skipped = skipped
        .into_iter()
        .map(|(kind, count)| SkippedItems {
            kind: kind.to_string(),
            count,
        })
        .collect();
    for (head, n) in unknown {
        f.warnings
            .push(format!("unknown item `{head}` ignored ({n}×)"));
    }
    Ok(f)
}

fn title_block(node: &Sexpr) -> SchTitleBlock {
    let text = |head: &str| {
        node.find(head)
            .and_then(|n| n.str_at(1))
            .unwrap_or_default()
            .to_string()
    };
    SchTitleBlock {
        title: text("title"),
        date: text("date"),
        rev: text("rev"),
        company: text("company"),
    }
}

fn at2(node: &Sexpr) -> Result<[f64; 2], ParseError> {
    at_of(node)
        .map(|[x, y, _]| [x, y])
        .ok_or_else(|| error(node, "item without a position"))
}

fn segment(node: &Sexpr) -> Result<[[f64; 2]; 2], ParseError> {
    match points(node).as_slice() {
        [a, b] => Ok([*a, *b]),
        _ => Err(error(node, "a wire needs exactly two points")),
    }
}

fn number(node: &Sexpr, head: &str) -> Option<u32> {
    node.find(head).and_then(|n| n.f64_at(1)).map(|v| v as u32)
}

fn yes_no(node: &Sexpr, head: &str) -> bool {
    node.find(head).is_none_or(|n| n.str_at(1) != Some("no"))
}

fn placed_symbol(node: &Sexpr, tilde_empty: bool) -> Result<SchSymbol, ParseError> {
    let lib_id = node
        .find("lib_id")
        .and_then(|n| n.str_at(1))
        .ok_or_else(|| error(node, "symbol without lib_id"))?
        .to_string();
    let mut properties = node
        .find_all("property")
        .map(property)
        .collect::<Result<Vec<_>, _>>()?;
    if tilde_empty {
        for p in &mut properties {
            if p.value == "~" {
                p.value.clear();
            }
        }
    }
    let instances = node
        .find("instances")
        .map(|i| {
            i.find_all("project")
                .flat_map(|p| p.find_all("path"))
                .map(instance)
                .collect()
        })
        .unwrap_or_default();
    Ok(SchSymbol {
        lib_name: node
            .find("lib_name")
            .and_then(|n| n.str_at(1))
            .map(String::from),
        at: at_of(node).ok_or_else(|| error(node, "symbol without a position"))?,
        mirror: node
            .find("mirror")
            .and_then(|m| m.str_at(1))
            .map(String::from),
        unit: number(node, "unit").unwrap_or(1),
        // `convert` before KiCad 10.
        body_style: number(node, "body_style")
            .or_else(|| number(node, "convert"))
            .unwrap_or(1),
        uuid: node
            .find("uuid")
            .and_then(|u| u.str_at(1))
            .map(String::from),
        in_bom: yes_no(node, "in_bom"),
        on_board: yes_no(node, "on_board"),
        properties,
        instances,
        lib_id,
    })
}

fn instance(path: &Sexpr) -> SchInstance {
    SchInstance {
        path: path.str_at(1).unwrap_or_default().to_string(),
        reference: path
            .find("reference")
            .and_then(|r| r.str_at(1))
            .unwrap_or_default()
            .to_string(),
        unit: number(path, "unit"),
    }
}

fn page(path: &Sexpr) -> SchPage {
    SchPage {
        path: path.str_at(1).unwrap_or_default().to_string(),
        page: path
            .find("page")
            .and_then(|p| p.str_at(1))
            .unwrap_or_default()
            .to_string(),
    }
}

fn label(node: &Sexpr, kind: SchLabelKind) -> Result<SchLabel, ParseError> {
    Ok(SchLabel {
        kind,
        text: node.str_at(1).unwrap_or_default().to_string(),
        at: at_of(node).ok_or_else(|| error(node, "label without a position"))?,
        shape: node
            .find("shape")
            .and_then(|s| s.str_at(1))
            .unwrap_or_default()
            .to_string(),
    })
}

fn sheet(node: &Sexpr) -> Result<SchSheet, ParseError> {
    let prop = |keys: &[&str]| {
        node.find_all("property")
            .find(|p| p.str_at(1).is_some_and(|k| keys.contains(&k)))
            .and_then(|p| p.str_at(2))
            .unwrap_or_default()
            .to_string()
    };
    let pins = node
        .find_all("pin")
        .map(|p| {
            Ok(SchSheetPin {
                name: p.str_at(1).unwrap_or_default().to_string(),
                shape: p.str_at(2).unwrap_or("bidirectional").to_string(),
                at: at_of(p).ok_or_else(|| error(p, "sheet pin without a position"))?,
            })
        })
        .collect::<Result<_, ParseError>>()?;
    Ok(SchSheet {
        uuid: node
            .find("uuid")
            .and_then(|u| u.str_at(1))
            .map(String::from),
        at: at2(node)?,
        size: node
            .find("size")
            .and_then(xy)
            .ok_or_else(|| error(node, "sheet without a size"))?,
        name: prop(&["Sheetname", "Sheet name"]),
        file: prop(&["Sheetfile", "Sheet file"]),
        pins,
        instances: node
            .find("instances")
            .map(|i| {
                i.find_all("project")
                    .flat_map(|p| p.find_all("path"))
                    .map(page)
                    .collect()
            })
            .unwrap_or_default(),
    })
}
