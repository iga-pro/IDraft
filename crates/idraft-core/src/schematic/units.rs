//! Lengths, points and placement transforms of the schematic.
//!
//! In memory a length is a whole number of nanometres (`i64`); in files and
//! in command parameters it is a number of millimetres. The y axis points
//! down, as on screen.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A length in nanometres.
pub type Nm = i64;

const NM_PER_MM: f64 = 1_000_000.0;

/// Millimetres → nanometres, rounded to the nearest nanometre.
pub fn mm(v: f64) -> Nm {
    (v * NM_PER_MM).round() as Nm
}

/// Nanometres → millimetres.
pub fn to_mm(v: Nm) -> f64 {
    v as f64 / NM_PER_MM
}

/// A point on a sheet. Serialized as `[x_mm, y_mm]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Pt {
    pub x: Nm,
    pub y: Nm,
}

impl Pt {
    pub const fn new(x: Nm, y: Nm) -> Self {
        Self { x, y }
    }

    pub fn from_mm(p: [f64; 2]) -> Self {
        Self::new(mm(p[0]), mm(p[1]))
    }

    pub fn to_mm(self) -> [f64; 2] {
        [to_mm(self.x), to_mm(self.y)]
    }
}

impl std::ops::Add for Pt {
    type Output = Pt;
    fn add(self, o: Pt) -> Pt {
        Pt::new(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for Pt {
    type Output = Pt;
    fn sub(self, o: Pt) -> Pt {
        Pt::new(self.x - o.x, self.y - o.y)
    }
}

impl Serialize for Pt {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_mm().serialize(s)
    }
}

impl<'de> Deserialize<'de> for Pt {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        <[f64; 2]>::deserialize(d).map(Pt::from_mm)
    }
}

impl JsonSchema for Pt {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Point".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let mut s = <[f64; 2]>::json_schema(generator);
        s.insert(
            "description".into(),
            "Point [x, y] in millimetres; y grows downwards.".into(),
        );
        s
    }
}

/// Rotation in steps of 90°, counter-clockwise on screen (as in KiCad).
/// Serialized as 0, 90, 180 or 270.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Rot {
    #[default]
    R0,
    R90,
    R180,
    R270,
}

impl Rot {
    pub fn degrees(self) -> u32 {
        match self {
            Rot::R0 => 0,
            Rot::R90 => 90,
            Rot::R180 => 180,
            Rot::R270 => 270,
        }
    }

    pub fn from_degrees(d: i64) -> Option<Rot> {
        match d.rem_euclid(360) {
            0 => Some(Rot::R0),
            90 => Some(Rot::R90),
            180 => Some(Rot::R180),
            270 => Some(Rot::R270),
            _ => None,
        }
    }

    /// The rotation after also turning by `o`.
    pub fn then(self, o: Rot) -> Rot {
        Rot::from_degrees(i64::from(self.degrees() + o.degrees())).expect("multiple of 90")
    }

    /// Turns a vector (y down) counter-clockwise on screen.
    pub fn turn(self, p: Pt) -> Pt {
        match self {
            Rot::R0 => p,
            Rot::R90 => Pt::new(p.y, -p.x),
            Rot::R180 => Pt::new(-p.x, -p.y),
            Rot::R270 => Pt::new(-p.y, p.x),
        }
    }
}

impl Serialize for Rot {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.degrees().serialize(s)
    }
}

impl<'de> Deserialize<'de> for Rot {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = i64::deserialize(d)?;
        Rot::from_degrees(v).ok_or_else(|| {
            serde::de::Error::custom(format!("rotation must be 0, 90, 180 or 270, not {v}"))
        })
    }
}

impl JsonSchema for Rot {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Rotation".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "integer",
            "enum": [0, 90, 180, 270],
            "description": "Rotation in degrees, counter-clockwise."
        })
    }
}

/// Mirror applied before the rotation: `x` flips about the X axis (up ↔
/// down), `y` about the Y axis (left ↔ right), as KiCad's `(mirror x|y)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mirror {
    #[default]
    None,
    X,
    Y,
}

impl Mirror {
    pub fn flip(self, p: Pt) -> Pt {
        match self {
            Mirror::None => p,
            Mirror::X => Pt::new(p.x, -p.y),
            Mirror::Y => Pt::new(-p.x, p.y),
        }
    }
}

/// Placement of a symbol: mirror, then rotate, then move to `at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Transform {
    pub at: Pt,
    #[serde(default)]
    pub rot: Rot,
    #[serde(default)]
    pub mirror: Mirror,
}

impl Transform {
    /// A point of the symbol's own drawing (nanometres, y down) on the sheet.
    pub fn apply(&self, local: Pt) -> Pt {
        self.at + self.rot.turn(self.mirror.flip(local))
    }

    /// A point of a KiCad library drawing (millimetres, y up) on the sheet.
    pub fn apply_lib(&self, lib: [f64; 2]) -> Pt {
        self.apply(Pt::new(mm(lib[0]), -mm(lib[1])))
    }
}

/// `#[serde(with = "as_mm")]` for a length field: millimetres in files.
pub mod as_mm {
    use super::{Nm, mm, to_mm};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &Nm, s: S) -> Result<S::Ok, S::Error> {
        to_mm(*v).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Nm, D::Error> {
        f64::deserialize(d).map(mm)
    }
}
