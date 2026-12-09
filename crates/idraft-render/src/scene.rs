//! Scene: a flat list of drawing primitives grouped by the object that owns
//! them. Colours are not stored; a [`Theme`] gives each [`Role`] its colour.

use schemars::JsonSchema;
use serde::de::{self, SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A point in nanometres, y down.
pub type P = [i64; 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rect {
    pub min: P,
    pub max: P,
}

impl Rect {
    /// An empty rectangle that any point or rectangle extends.
    pub const EMPTY: Rect = Rect {
        min: [i64::MAX, i64::MAX],
        max: [i64::MIN, i64::MIN],
    };

    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0] || self.min[1] > self.max[1]
    }

    pub fn add_point(&mut self, p: P) {
        self.min = [self.min[0].min(p[0]), self.min[1].min(p[1])];
        self.max = [self.max[0].max(p[0]), self.max[1].max(p[1])];
    }

    pub fn union(&mut self, o: &Rect) {
        if !o.is_empty() {
            self.add_point(o.min);
            self.add_point(o.max);
        }
    }

    /// Grows by `d` on every side.
    pub fn grown(&self, d: i64) -> Rect {
        Rect {
            min: [self.min[0] - d, self.min[1] - d],
            max: [self.max[0] + d, self.max[1] + d],
        }
    }
}

/// What a primitive is; decides its colour and layer.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Frame,
    SheetBox,
    BodyFill,
    Body,
    Wire,
    Bus,
    Junction,
    NoConnect,
    Pin,
    PinName,
    PinNumber,
    Field,
    Label,
    GlobalLabel,
    HierLabel,
    Power,
    SheetPin,
    Text,
    ErcError,
    ErcWarning,
    Highlight,
}

impl Role {
    pub const ALL: [Role; 21] = [
        Role::Frame,
        Role::SheetBox,
        Role::BodyFill,
        Role::Body,
        Role::Wire,
        Role::Bus,
        Role::Junction,
        Role::NoConnect,
        Role::Pin,
        Role::PinName,
        Role::PinNumber,
        Role::Field,
        Role::Label,
        Role::GlobalLabel,
        Role::HierLabel,
        Role::Power,
        Role::SheetPin,
        Role::Text,
        Role::ErcError,
        Role::ErcWarning,
        Role::Highlight,
    ];
}

/// How a closed shape is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    #[default]
    None,
    /// With the stroke colour of the role.
    Solid,
    /// With the theme's body background colour.
    Background,
}

/// One drawing command of a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathCmd {
    M(P),
    L(P),
    /// Quadratic curve: control point, end.
    Q(P, P),
    /// Cubic curve: two control points, end.
    C(P, P, P),
    Z,
}

impl PathCmd {
    /// Every point the command names, control points included.
    pub fn all_points(&self) -> Vec<P> {
        match *self {
            PathCmd::M(p) | PathCmd::L(p) => vec![p],
            PathCmd::Q(a, b) => vec![a, b],
            PathCmd::C(a, b, c) => vec![a, b, c],
            PathCmd::Z => vec![],
        }
    }
}

/// Serialized as `["M", x, y]`, `["Q", cx, cy, x, y]`, `["Z"]`, …
impl Serialize for PathCmd {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let (tag, pts) = match self {
            PathCmd::M(_) => ("M", self.all_points()),
            PathCmd::L(_) => ("L", self.all_points()),
            PathCmd::Q(..) => ("Q", self.all_points()),
            PathCmd::C(..) => ("C", self.all_points()),
            PathCmd::Z => ("Z", vec![]),
        };
        let mut seq = s.serialize_seq(Some(1 + pts.len() * 2))?;
        seq.serialize_element(tag)?;
        for p in pts {
            seq.serialize_element(&p[0])?;
            seq.serialize_element(&p[1])?;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for PathCmd {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = PathCmd;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str(r#"a path command like ["M", x, y]"#)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<PathCmd, A::Error> {
                let tag: String = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::custom("empty path command"))?;
                let mut n = Vec::new();
                while let Some(v) = seq.next_element::<i64>()? {
                    n.push(v);
                }
                let p = |i: usize| [n[2 * i], n[2 * i + 1]];
                let want = match tag.as_str() {
                    "M" | "L" => 2,
                    "Q" => 4,
                    "C" => 6,
                    "Z" => 0,
                    t => return Err(de::Error::custom(format!("unknown path command {t}"))),
                };
                if n.len() != want {
                    return Err(de::Error::custom(format!("{tag} takes {want} numbers")));
                }
                Ok(match tag.as_str() {
                    "M" => PathCmd::M(p(0)),
                    "L" => PathCmd::L(p(0)),
                    "Q" => PathCmd::Q(p(0), p(1)),
                    "C" => PathCmd::C(p(0), p(1), p(2)),
                    _ => PathCmd::Z,
                })
            }
        }
        d.deserialize_seq(V)
    }
}

impl JsonSchema for PathCmd {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "PathCmd".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "array",
            "description": "[\"M\"|\"L\", x, y] | [\"Q\", cx, cy, x, y] | [\"C\", c1x, c1y, c2x, c2y, x, y] | [\"Z\"]; nanometres",
            "items": { "type": ["string", "integer"] }
        })
    }
}

/// One drawing primitive. Widths and coordinates in nanometres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum Prim {
    Line {
        a: P,
        b: P,
        w: i64,
        role: Role,
    },
    /// Circular arc through three points.
    Arc {
        start: P,
        mid: P,
        end: P,
        w: i64,
        role: Role,
    },
    Circle {
        c: P,
        r: i64,
        w: i64,
        fill: Fill,
        role: Role,
    },
    Rect {
        a: P,
        b: P,
        w: i64,
        fill: Fill,
        role: Role,
    },
    Poly {
        pts: Vec<P>,
        w: i64,
        fill: Fill,
        role: Role,
    },
    /// A filled outline (letters) or a stroked path when `w > 0`.
    Path {
        d: Vec<PathCmd>,
        w: i64,
        fill: Fill,
        role: Role,
    },
}

impl Prim {
    pub fn role(&self) -> Role {
        match self {
            Prim::Line { role, .. }
            | Prim::Arc { role, .. }
            | Prim::Circle { role, .. }
            | Prim::Rect { role, .. }
            | Prim::Poly { role, .. }
            | Prim::Path { role, .. } => *role,
        }
    }

    /// Bounding box including half the stroke width.
    pub fn bbox(&self) -> Rect {
        let mut r = Rect::EMPTY;
        let w = match self {
            Prim::Line { a, b, w, .. } => {
                r.add_point(*a);
                r.add_point(*b);
                *w
            }
            Prim::Arc {
                start, mid, end, w, ..
            } => {
                // The arc stays inside its circle; use the circle's box.
                match circle_through(*start, *mid, *end) {
                    Some((c, rad)) => {
                        r.add_point([c[0] - rad, c[1] - rad]);
                        r.add_point([c[0] + rad, c[1] + rad]);
                    }
                    None => {
                        r.add_point(*start);
                        r.add_point(*end);
                    }
                }
                *w
            }
            Prim::Circle { c, r: rad, w, .. } => {
                r.add_point([c[0] - rad, c[1] - rad]);
                r.add_point([c[0] + rad, c[1] + rad]);
                *w
            }
            Prim::Rect { a, b, w, .. } => {
                r.add_point(*a);
                r.add_point(*b);
                *w
            }
            Prim::Poly { pts, w, .. } => {
                pts.iter().for_each(|p| r.add_point(*p));
                *w
            }
            Prim::Path { d, w, .. } => {
                d.iter()
                    .flat_map(PathCmd::all_points)
                    .for_each(|p| r.add_point(p));
                *w
            }
        };
        if r.is_empty() { r } else { r.grown(w / 2) }
    }
}

/// Centre and radius of the circle through three points; `None` when they
/// are on one line.
pub fn circle_through(a: P, b: P, c: P) -> Option<(P, i64)> {
    let (ax, ay) = (a[0] as f64, a[1] as f64);
    let (bx, by) = (b[0] as f64, b[1] as f64);
    let (cx, cy) = (c[0] as f64, c[1] as f64);
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-6 {
        return None;
    }
    let a2 = ax * ax + ay * ay;
    let b2 = bx * bx + by * by;
    let c2 = cx * cx + cy * cy;
    let ux = (a2 * (by - cy) + b2 * (cy - ay) + c2 * (ay - by)) / d;
    let uy = (a2 * (cx - bx) + b2 * (ax - cx) + c2 * (bx - ax)) / d;
    let r = ((ax - ux).powi(2) + (ay - uy).powi(2)).sqrt();
    Some(([ux.round() as i64, uy.round() as i64], r.round() as i64))
}

/// The primitives of one object (`owner` is its id, or a name like
/// `frame:<sheet>` for things that are not entities).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Chunk {
    pub owner: String,
    pub bbox: Rect,
    pub prims: Vec<Prim>,
}

impl Chunk {
    pub fn new(owner: impl Into<String>, prims: Vec<Prim>) -> Chunk {
        let mut bbox = Rect::EMPTY;
        prims.iter().for_each(|p| bbox.union(&p.bbox()));
        Chunk {
            owner: owner.into(),
            bbox,
            prims,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Scene {
    pub bbox: Rect,
    pub chunks: Vec<Chunk>,
}

impl Scene {
    pub fn new(chunks: Vec<Chunk>) -> Scene {
        let mut bbox = Rect::EMPTY;
        chunks.iter().for_each(|c| bbox.union(&c.bbox));
        Scene { bbox, chunks }
    }
}

/// An RGBA colour.
pub type Rgba = [u8; 4];

/// Colours of every role, plus page and body backgrounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Theme {
    pub name: String,
    pub background: Rgba,
    pub body_background: Rgba,
    pub colors: Vec<(Role, Rgba)>,
}

impl Theme {
    pub fn color(&self, role: Role) -> Rgba {
        self.colors
            .iter()
            .find(|(r, _)| *r == role)
            .map(|(_, c)| *c)
            .unwrap_or([0, 0, 0, 255])
    }

    fn build(name: &str, background: Rgba, body_background: Rgba, f: fn(Role) -> Rgba) -> Theme {
        Theme {
            name: name.into(),
            background,
            body_background,
            colors: Role::ALL.iter().map(|r| (*r, f(*r))).collect(),
        }
    }

    /// Paper-like light theme; the UI mirrors these as `--color-sch-*`.
    pub fn light() -> Theme {
        Theme::build(
            "light",
            [0xf8, 0xf6, 0xf0, 255],
            [0xff, 0xfb, 0xe6, 255],
            |r| match r {
                Role::Frame => [0x8a, 0x4b, 0x3c, 255],
                Role::SheetBox | Role::SheetPin => [0x7a, 0x3e, 0x9d, 255],
                Role::BodyFill => [0xff, 0xfb, 0xe6, 255],
                Role::Body => [0x84, 0x00, 0x00, 255],
                Role::Wire | Role::Junction => [0x00, 0x7a, 0x3d, 255],
                Role::Bus => [0x00, 0x4f, 0xa3, 255],
                Role::NoConnect => [0x1f, 0x3f, 0xbf, 255],
                Role::Pin => [0x84, 0x00, 0x00, 255],
                Role::PinName => [0x00, 0x64, 0x64, 255],
                Role::PinNumber => [0x84, 0x00, 0x00, 255],
                Role::Field => [0x00, 0x64, 0x64, 255],
                Role::Label | Role::Text => [0x1a, 0x1a, 0x1a, 255],
                Role::GlobalLabel | Role::HierLabel => [0x84, 0x00, 0x00, 255],
                Role::Power => [0x84, 0x00, 0x00, 255],
                Role::ErcError => [0xd0, 0x1f, 0x1f, 255],
                Role::ErcWarning => [0xd9, 0x8a, 0x00, 255],
                Role::Highlight => [0xff, 0x9f, 0x1c, 200],
            },
        )
    }

    pub fn dark() -> Theme {
        Theme::build(
            "dark",
            [0x16, 0x19, 0x1d, 255],
            [0x24, 0x22, 0x1c, 255],
            |r| match r {
                Role::Frame => [0xc0, 0x7a, 0x66, 255],
                Role::SheetBox | Role::SheetPin => [0xc0, 0x8c, 0xe0, 255],
                Role::BodyFill => [0x24, 0x22, 0x1c, 255],
                Role::Body => [0xe0, 0x6c, 0x5c, 255],
                Role::Wire | Role::Junction => [0x4c, 0xd1, 0x7f, 255],
                Role::Bus => [0x5c, 0xa8, 0xff, 255],
                Role::NoConnect => [0x7f, 0x9c, 0xff, 255],
                Role::Pin => [0xe0, 0x6c, 0x5c, 255],
                Role::PinName => [0x5c, 0xd6, 0xd0, 255],
                Role::PinNumber => [0xe0, 0x6c, 0x5c, 255],
                Role::Field => [0x5c, 0xd6, 0xd0, 255],
                Role::Label | Role::Text => [0xe8, 0xe6, 0xe0, 255],
                Role::GlobalLabel | Role::HierLabel => [0xff, 0x8a, 0x70, 255],
                Role::Power => [0xe0, 0x6c, 0x5c, 255],
                Role::ErcError => [0xff, 0x52, 0x52, 255],
                Role::ErcWarning => [0xff, 0xb3, 0x2e, 255],
                Role::Highlight => [0xff, 0xc8, 0x57, 200],
            },
        )
    }
}
