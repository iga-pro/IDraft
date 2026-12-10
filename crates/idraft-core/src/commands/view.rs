//! What the agent sees and shows: screenshots and highlights.

use base64::Engine as _;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::sch::{invalid, not_found, require_sheet, root_sheet};
use crate::engine::{Ctx, Session, no_project};
use crate::error::CoreError;
use crate::model::{Document, Entity, EntityId};
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::scene::sheet_scene;
use crate::schematic::units::Pt;
use idraft_render::png::png;
use idraft_render::scene::{Rect, Scene, Theme};

/// Largest screenshot side, in pixels.
pub const MAX_SIDE: u32 = 4096;

#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    #[default]
    Schematic,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThemeName {
    #[default]
    Light,
    Dark,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotParams {
    /// What to draw; only `schematic` for now.
    #[serde(default)]
    pub target: Target,
    /// Sheet to draw. Omit for the root sheet.
    #[serde(default)]
    pub sheet: Option<EntityId>,
    /// Part of the sheet, `[[x1, y1], [x2, y2]]` mm. Omit for the whole page.
    #[serde(default)]
    pub area: Option<[Pt; 2]>,
    /// Pixels, 16–4096. Default 1600.
    #[serde(default)]
    pub width: Option<u32>,
    /// Pixels, 16–4096. Default 1000.
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub theme: ThemeName,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Image {
    pub mime: String,
    /// Base64.
    pub data: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Screenshot {
    pub image: Image,
    /// The drawn area, `[[x1, y1], [x2, y2]]` mm.
    pub area: [Pt; 2],
    pub sheet: EntityId,
    pub width: u32,
    pub height: u32,
}

fn side(v: Option<u32>, default: u32, name: &str) -> Result<u32, CoreError> {
    let v = v.unwrap_or(default);
    if !(16..=MAX_SIDE).contains(&v) {
        return Err(invalid(format!(
            "{name} must be 16–{MAX_SIDE} pixels, got {v}"
        )));
    }
    Ok(v)
}

/// The sheet named, or the root.
pub(crate) fn sheet_or_root(
    doc: &Document,
    sheet: Option<EntityId>,
) -> Result<EntityId, CoreError> {
    match sheet {
        Some(s) => {
            require_sheet(doc, &s)?;
            Ok(s)
        }
        None => root_sheet(doc).ok_or_else(|| not_found("the schematic has no sheets yet")),
    }
}

/// The whole page of a sheet (its paper), grown to hold anything drawn
/// off the paper.
pub(crate) fn page_area(doc: &Document, sheet: &EntityId, scene: &Scene) -> Rect {
    let size = match doc.entities.get(sheet) {
        Some(Entity::Sheet(s)) => s.frame.size(),
        _ => Pt::new(0, 0),
    };
    let mut r = Rect {
        min: [0, 0],
        max: [size.x, size.y],
    };
    for c in scene
        .chunks
        .iter()
        .filter(|c| !c.owner.starts_with("frame:"))
    {
        r.union(&c.bbox);
    }
    r
}

fn view_screenshot_2d(ctx: &mut Ctx, p: ScreenshotParams) -> Result<Screenshot, CoreError> {
    let width = side(p.width, 1600, "width")?;
    let height = side(p.height, 1000, "height")?;
    let doc = ctx.doc()?;
    let sheet = sheet_or_root(doc, p.sheet)?;
    let scene = match p.target {
        Target::Schematic => sheet_scene(doc, &sheet, None),
    };
    let area = match p.area {
        Some([a, b]) => {
            let r = Rect {
                min: [a.x.min(b.x), a.y.min(b.y)],
                max: [a.x.max(b.x), a.y.max(b.y)],
            };
            if r.max[0] == r.min[0] || r.max[1] == r.min[1] {
                return Err(invalid("the area has no width or height"));
            }
            r
        }
        None => page_area(doc, &sheet, &scene),
    };
    let theme = match p.theme {
        ThemeName::Light => Theme::light(),
        ThemeName::Dark => Theme::dark(),
    };
    let bytes = png(&scene, area, width, height, &theme);
    Ok(Screenshot {
        image: Image {
            mime: "image/png".into(),
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        },
        area: [
            Pt::new(area.min[0], area.min[1]),
            Pt::new(area.max[0], area.max[1]),
        ],
        sheet,
        width,
        height,
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HighlightParams {
    /// Objects to show.
    #[serde(default)]
    pub ids: Vec<EntityId>,
    /// A net to show on every sheet (name or alias).
    #[serde(default)]
    pub net: Option<String>,
    /// The net at a point of a sheet (a wire, pin or label there), shown on
    /// every sheet.
    #[serde(default)]
    pub at: Option<SheetPoint>,
    /// How long, 1–30 s. Default 5.
    #[serde(default)]
    pub seconds: Option<u32>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Shown {
    /// False when no window is open to show it (headless mode).
    pub shown: bool,
    pub ids: Vec<EntityId>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SheetPoint {
    pub sheet: EntityId,
    /// `[x, y]` mm.
    pub point: Pt,
}

fn view_highlight(ctx: &mut Ctx, p: HighlightParams) -> Result<Shown, CoreError> {
    let seconds = p.seconds.unwrap_or(5);
    if !(1..=30).contains(&seconds) {
        return Err(invalid(format!("seconds must be 1–30, got {seconds}")));
    }
    if p.ids.is_empty() && p.net.is_none() && p.at.is_none() {
        return Err(invalid("give `ids`, `net` or `at`"));
    }
    let mut ids = p.ids;
    {
        let Session { doc, conn, .. } = &mut *ctx.session;
        let doc = doc.as_ref().ok_or_else(no_project)?;
        if let Some(id) = ids.iter().find(|id| !doc.entities.contains_key(id)) {
            return Err(not_found(format!("entity {} not found", id.0)));
        }
        let c = conn.get(doc);
        let mut groups = Vec::new();
        if let Some(name) = &p.net {
            let group = c
                .nets()
                .iter()
                .find(|g| g.name == *name || g.aliases.contains(name))
                .ok_or_else(|| not_found(format!("no net named {name}")))?;
            groups.push(group);
        }
        if let Some(at) = &p.at {
            let net = c
                .net_of(&at.sheet, at.point)
                .ok_or_else(|| not_found("no net at that point"))?;
            groups.push(&c.nets()[net.0]);
        }
        for group in groups {
            for (s, k) in &group.members {
                let Some(sub) = c.subnet(s, *k) else { continue };
                ids.extend(sub.wires.iter().cloned());
                ids.extend(sub.labels.iter().map(|l| l.0.clone()));
                ids.extend(sub.pins.iter().map(|x| x.symbol.clone()));
            }
        }
    }
    ids.sort();
    ids.dedup();
    let shown = ctx.viewer().is_some_and(|v| v.highlight(&ids, seconds));
    Ok(Shown { shown, ids })
}

pub(crate) fn register(r: &mut Registry) {
    r.register(TypedCommand::boxed(
        "view_screenshot_2d",
        CommandKind::Query,
        "A PNG picture of a schematic sheet (or part of it), drawn exactly as the window \
         draws it. Default 1600×1000, at most 4096 per side.",
        view_screenshot_2d,
    ));
    r.register(TypedCommand::boxed(
        "view_highlight",
        CommandKind::Query,
        "Show the person some objects or a net by highlighting them in the window for a \
         few seconds. Returns shown: false when no window is open.",
        view_highlight,
    ));
}
