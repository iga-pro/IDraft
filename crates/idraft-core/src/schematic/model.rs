//! Schematic objects stored in the document's entity store.
//!
//! Every object that is drawn on a sheet names that sheet in `sheet`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::units::{Nm, Pt, Rot, Transform, mm};
use crate::model::EntityId;

/// Paper size of a sheet's frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum Frame {
    #[default]
    A4,
    A3,
    A2,
    Letter,
}

impl Frame {
    /// Width and height in nanometres (landscape, as KiCad).
    pub fn size(self) -> Pt {
        let (w, h) = match self {
            Frame::A4 => (297.0, 210.0),
            Frame::A3 => (420.0, 297.0),
            Frame::A2 => (594.0, 420.0),
            Frame::Letter => (279.4, 215.9),
        };
        Pt::new(mm(w), mm(h))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct TitleBlock {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub author: String,
}

/// One sheet of the schematic. The root sheet has no parent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Sheet {
    pub name: String,
    #[serde(default)]
    pub frame: Frame,
    #[serde(default)]
    pub title_block: TitleBlock,
    /// Page number shown in the title block and used by annotation.
    pub page: u32,
    #[serde(default)]
    pub parent: Option<EntityId>,
}

/// Electrical direction of a label or sheet pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LabelShape {
    Input,
    Output,
    #[default]
    Bidirectional,
    TriState,
    Passive,
}

/// The box of a child sheet drawn on its parent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SheetSymbol {
    /// The sheet this box is drawn on.
    pub sheet: EntityId,
    /// The sheet this box opens.
    pub child: EntityId,
    /// Top-left corner.
    pub at: Pt,
    pub size: Pt,
    #[serde(default)]
    pub pins: Vec<SheetPin>,
}

/// A connection point on a sheet box; matches a hierarchical label inside.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SheetPin {
    pub name: String,
    #[serde(default)]
    pub shape: LabelShape,
    /// On the edge of the box.
    pub at: Pt,
}

/// A copy of a library symbol kept in the project, shared by its instances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LibSymbol {
    /// `Library:Name`, e.g. `Device:R`.
    pub lib_id: String,
    /// Library name as the component libraries reported it.
    pub library: String,
    pub symbol: idraft_kicad::symbol::Symbol,
}

/// A text field of a placed symbol (`Reference`, `Value`, …).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Field {
    pub key: String,
    pub value: String,
    pub at: Pt,
    #[serde(default)]
    pub rot: Rot,
    pub visible: bool,
    /// Letter height; millimetres in files.
    #[serde(default = "field_size", with = "super::units::as_mm")]
    #[schemars(with = "f64")]
    pub size: Nm,
    /// Which end of the text, as drawn, sits on `at`.
    #[serde(default, skip_serializing_if = "HJustify::is_center")]
    pub justify: HJustify,
}

/// KiCad's usual text size, 1.27 mm.
pub const FIELD_SIZE: Nm = 1_270_000;

fn field_size() -> Nm {
    FIELD_SIZE
}

/// Horizontal alignment of a text on its anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HJustify {
    /// The text starts at the anchor.
    Left,
    #[default]
    Center,
    /// The text ends at the anchor.
    Right,
}

impl HJustify {
    fn is_center(&self) -> bool {
        *self == HJustify::Center
    }
}

/// A part placed on a sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SymbolInstance {
    pub sheet: EntityId,
    /// The [`LibSymbol`] this is a copy of.
    pub lib: EntityId,
    /// Unit of a multi-unit part, from 1.
    pub unit: u32,
    /// 1 = normal, 2 = De Morgan alternative.
    pub body_style: u32,
    pub transform: Transform,
    pub fields: Vec<Field>,
    pub in_bom: bool,
    pub on_board: bool,
}

impl SymbolInstance {
    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.as_str())
    }

    pub fn reference(&self) -> &str {
        self.field("Reference").unwrap_or("")
    }
}

/// A straight wire (or bus) segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Wire {
    pub sheet: EntityId,
    pub a: Pt,
    pub b: Pt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Junction {
    pub sheet: EntityId,
    pub at: Pt,
}

/// "Do not connect" flag on a pin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NoConnect {
    pub sheet: EntityId,
    pub at: Pt,
}

/// A slanted wire entry into a bus: from `at` to `at + size`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BusEntry {
    pub sheet: EntityId,
    pub at: Pt,
    pub size: Pt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LabelKind {
    /// Joins wires with the same name on one sheet.
    Local,
    /// Joins wires with the same name on every sheet.
    Global,
    /// Connects to the matching pin of the sheet's box on the parent.
    Hierarchical,
}

/// A net label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Label {
    pub sheet: EntityId,
    pub kind: LabelKind,
    pub text: String,
    /// Connection point.
    pub at: Pt,
    #[serde(default)]
    pub rot: Rot,
    #[serde(default)]
    pub shape: LabelShape,
}

/// Free text on a sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Text {
    pub sheet: EntityId,
    pub text: String,
    pub at: Pt,
    #[serde(default)]
    pub rot: Rot,
    /// Letter height; millimetres in files.
    #[serde(with = "super::units::as_mm")]
    #[schemars(with = "f64")]
    pub size: Nm,
}

/// Order in which annotation numbers parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationOrder {
    /// Left to right, then top to bottom.
    #[default]
    XThenY,
    /// Top to bottom, then left to right.
    YThenX,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct AnnotationSettings {
    #[serde(default)]
    pub order: AnnotationOrder,
    /// Sheet 1 numbers from 101, sheet 2 from 201, …
    #[serde(default)]
    pub per_sheet_hundreds: bool,
}

/// Default grid: 1.27 mm (50 mil), as KiCad.
pub const DEFAULT_GRID: Nm = 1_270_000;

/// Schematic-wide settings; one per document, created with the first sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SchematicSettings {
    /// Grid step; millimetres in files.
    #[serde(with = "super::units::as_mm")]
    #[schemars(with = "f64")]
    pub grid: Nm,
    #[serde(default)]
    pub annotation: AnnotationSettings,
    /// Rule levels, the pin conflict matrix and exclusions.
    #[serde(default)]
    pub erc: super::erc::ErcSettings,
    /// KiCad bus aliases: a name that stands for a list of members.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bus_aliases: BTreeMap<String, Vec<String>>,
}

impl Default for SchematicSettings {
    fn default() -> Self {
        Self {
            grid: DEFAULT_GRID,
            annotation: AnnotationSettings::default(),
            erc: super::erc::ErcSettings::default(),
            bus_aliases: BTreeMap::new(),
        }
    }
}
