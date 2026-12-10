//! Text as outlines. Letters come from the embedded IBM Plex Sans; a letter
//! it lacks (Chinese, for example) comes from a system font; a letter no
//! font has is drawn as a box.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use ttf_parser::{Face, GlyphId, OutlineBuilder};

use crate::scene::{P, PathCmd, Rect};

static PLEX: &[u8] = include_bytes!("../fonts/IBMPlexSans-Regular.ttf");

/// Distance between baselines, in letter heights.
const LINE_PITCH: f64 = 1.62;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    /// The top of capital letters is at the anchor.
    Top,
    Center,
    /// The baseline of the last line is at the anchor.
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextStyle {
    /// Height of capital letters, nanometres (KiCad's text size).
    pub size: i64,
    pub h: HAlign,
    pub v: VAlign,
    /// Degrees, counter-clockwise on screen: 0, 90, 180 or 270.
    pub angle: u32,
}

struct Font {
    face: Face<'static>,
    /// Font units → letter heights.
    per_cap: f64,
}

impl Font {
    fn new(face: Face<'static>) -> Font {
        let cap = face
            .capital_height()
            .filter(|h| *h > 0)
            .map(f64::from)
            .unwrap_or(f64::from(face.units_per_em()) * 0.7);
        Font {
            face,
            per_cap: 1.0 / cap,
        }
    }
}

fn plex() -> &'static Font {
    static F: OnceLock<Font> = OnceLock::new();
    F.get_or_init(|| Font::new(Face::parse(PLEX, 0).expect("embedded font parses")))
}

/// System fonts, searched only when Plex lacks a letter.
struct Fallback {
    db: fontdb::Database,
    loaded: HashMap<fontdb::ID, &'static Font>,
    by_char: HashMap<char, Option<&'static Font>>,
}

fn fallback() -> &'static Mutex<Fallback> {
    static F: OnceLock<Mutex<Fallback>> = OnceLock::new();
    F.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        // A catch-all font answers for every letter with a placeholder;
        // drop it so a missing letter draws our own box on every system.
        let catch_all: Vec<fontdb::ID> = db
            .faces()
            .filter(|f| f.families.iter().any(|(name, _)| is_catch_all(name)))
            .map(|f| f.id)
            .collect();
        for id in catch_all {
            db.remove_face(id);
        }
        Mutex::new(Fallback {
            db,
            loaded: HashMap::new(),
            by_char: HashMap::new(),
        })
    })
}

impl Fallback {
    fn find(&mut self, c: char) -> Option<&'static Font> {
        if let Some(f) = self.by_char.get(&c) {
            return *f;
        }
        let ids: Vec<fontdb::ID> = self.db.faces().map(|f| f.id).collect();
        let mut found = None;
        for id in ids {
            let has = self
                .db
                .with_face_data(id, |data, index| {
                    Face::parse(data, index)
                        .ok()
                        .and_then(|f| f.glyph_index(c))
                        .is_some()
                })
                .unwrap_or(false);
            if has {
                found = self.load(id);
                if found.is_some() {
                    break;
                }
            }
        }
        self.by_char.insert(c, found);
        found
    }

    fn load(&mut self, id: fontdb::ID) -> Option<&'static Font> {
        if let Some(f) = self.loaded.get(&id) {
            return Some(*f);
        }
        let (data, index) = self.db.with_face_data(id, |d, i| (d.to_vec(), i))?;
        // Kept for the life of the process, like the embedded font.
        let data: &'static [u8] = Box::leak(data.into_boxed_slice());
        let face = Face::parse(data, index).ok()?;
        let font: &'static Font = Box::leak(Box::new(Font::new(face)));
        self.loaded.insert(id, font);
        Some(font)
    }
}

/// True for fonts that claim every code point, such as macOS "LastResort".
fn is_catch_all(family: &str) -> bool {
    let squashed: String = family
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    squashed.starts_with("lastresort")
}

/// The font that has `c`, if any.
fn font_for(c: char) -> Option<(&'static Font, GlyphId)> {
    let p = plex();
    if let Some(g) = p.face.glyph_index(c) {
        return Some((p, g));
    }
    let f = fallback().lock().ok()?.find(c)?;
    Some((f, f.face.glyph_index(c)?))
}

fn is_blank(c: char) -> bool {
    c.is_whitespace() || c.is_control()
}

/// True when some letter of `text` is in no available font.
pub fn has_missing_glyphs(text: &str) -> bool {
    text.chars().any(|c| !is_blank(c) && font_for(c).is_none())
}

/// Advance of one letter, in letter heights.
fn advance(c: char) -> f64 {
    match font_for(c) {
        Some((f, g)) => f64::from(f.face.glyph_hor_advance(g).unwrap_or(0)) * f.per_cap,
        None if c == ' ' => 0.3,
        None if is_blank(c) => 0.0,
        None => 0.75,
    }
}

fn line_width(line: &str) -> f64 {
    line.chars().map(advance).sum()
}

/// Width of the widest line, nanometres.
pub fn measure(text: &str, size: i64) -> i64 {
    let w = text.split('\n').map(line_width).fold(0.0, f64::max);
    (w * size as f64).round() as i64
}

/// Collects a glyph outline in letter-height units, y down.
struct Collect<'a> {
    out: &'a mut Vec<[f64; 2]>,
    cmds: &'a mut Vec<(char, usize)>,
    scale: f64,
    dx: f64,
    dy: f64,
}

impl Collect<'_> {
    fn pt(&mut self, x: f32, y: f32) {
        self.out.push([
            self.dx + f64::from(x) * self.scale,
            self.dy - f64::from(y) * self.scale,
        ]);
    }
}

impl OutlineBuilder for Collect<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.cmds.push(('M', 1));
        self.pt(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.cmds.push(('L', 1));
        self.pt(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.cmds.push(('Q', 2));
        self.pt(x1, y1);
        self.pt(x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.cmds.push(('C', 3));
        self.pt(x1, y1);
        self.pt(x2, y2);
        self.pt(x, y);
    }
    fn close(&mut self) {
        self.cmds.push(('Z', 0));
    }
}

/// The outline of `text` anchored at `at` (nanometres, y down). Lines are
/// separated by `\n`. Fill the result with the non-zero rule.
pub fn outline(text: &str, at: P, style: &TextStyle) -> Vec<PathCmd> {
    let lines: Vec<&str> = text.split('\n').collect();
    let n = lines.len() as f64;
    // Baseline of the first line, in letter heights below the anchor.
    let first = match style.v {
        VAlign::Top => 1.0,
        VAlign::Center => 1.0 - (1.0 + (n - 1.0) * LINE_PITCH) / 2.0,
        VAlign::Bottom => -(n - 1.0) * LINE_PITCH,
    };
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let mut cmds: Vec<(char, usize)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let width = line_width(line);
        let mut x = match style.h {
            HAlign::Left => 0.0,
            HAlign::Center => -width / 2.0,
            HAlign::Right => -width,
        };
        let base = first + i as f64 * LINE_PITCH;
        for c in line.chars() {
            if is_blank(c) {
                x += advance(c);
                continue;
            }
            match font_for(c) {
                Some((f, g)) => {
                    let mut col = Collect {
                        out: &mut pts,
                        cmds: &mut cmds,
                        scale: f.per_cap,
                        dx: x,
                        dy: base,
                    };
                    f.face.outline_glyph(g, &mut col);
                }
                None => missing_box(x, base, &mut pts, &mut cmds),
            }
            x += advance(c);
        }
    }
    place(&pts, &cmds, at, style)
}

/// A rectangle with a hole: the usual mark for a letter no font has.
fn missing_box(x: f64, base: f64, pts: &mut Vec<[f64; 2]>, cmds: &mut Vec<(char, usize)>) {
    let (l, r, t, b) = (x + 0.08, x + 0.67, base - 1.0, base);
    let i = 0.08;
    for (corners, ccw) in [((l, r, t, b), false), ((l + i, r - i, t + i, b - i), true)] {
        let (l, r, t, b) = corners;
        let mut ring = [[l, t], [r, t], [r, b], [l, b]];
        if ccw {
            ring.reverse();
        }
        cmds.push(('M', 1));
        pts.push(ring[0]);
        for p in &ring[1..] {
            cmds.push(('L', 1));
            pts.push(*p);
        }
        cmds.push(('Z', 0));
    }
}

/// Scales letter-height units to nanometres, rotates, moves to `at`.
fn place(pts: &[[f64; 2]], cmds: &[(char, usize)], at: P, style: &TextStyle) -> Vec<PathCmd> {
    let s = style.size as f64;
    let tr = |p: [f64; 2]| -> P {
        let (x, y) = (p[0] * s, p[1] * s);
        let (x, y) = match style.angle % 360 {
            90 => (y, -x),
            180 => (-x, -y),
            270 => (-y, x),
            _ => (x, y),
        };
        [at[0] + x.round() as i64, at[1] + y.round() as i64]
    };
    let mut out = Vec::with_capacity(cmds.len());
    let mut k = 0;
    for &(c, n) in cmds {
        let p = |j: usize| tr(pts[k + j]);
        out.push(match c {
            'M' => PathCmd::M(p(0)),
            'L' => PathCmd::L(p(0)),
            'Q' => PathCmd::Q(p(0), p(1)),
            'C' => PathCmd::C(p(0), p(1), p(2)),
            _ => PathCmd::Z,
        });
        k += n;
    }
    out
}

/// Bounding box of a path (control points included).
pub fn bbox_of(path: &[PathCmd]) -> Rect {
    let mut r = Rect::EMPTY;
    path.iter()
        .flat_map(PathCmd::all_points)
        .for_each(|p| r.add_point(p));
    r
}

#[cfg(test)]
mod fallback_tests {
    use super::is_catch_all;

    #[test]
    fn catch_all_fonts_are_not_fallbacks() {
        // macOS ships "LastResort", which claims every code point.
        assert!(is_catch_all("LastResort"));
        assert!(is_catch_all(".LastResort"));
        assert!(is_catch_all("Last Resort High-Efficiency"));
        assert!(!is_catch_all("PingFang SC"));
        assert!(!is_catch_all("Noto Sans CJK SC"));
    }
}
