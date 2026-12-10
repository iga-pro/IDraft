//! PDF and SVG export of the schematic.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::sch::{invalid, list_sheets};
use super::view::{page_area, sheet_or_root};
use crate::engine::Ctx;
use crate::error::{CoreError, ErrorCode};
use crate::model::{Document, Entity, EntityId};
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::scene::sheet_scene;
use crate::schematic::units::to_mm;
use idraft_render::pdf::{PdfMeta, PdfPage, pdf};
use idraft_render::scene::Theme;
use idraft_render::svg::svg;

fn write(path: &str, bytes: &[u8]) -> Result<PathBuf, CoreError> {
    if path.trim().is_empty() {
        return Err(invalid("give a file path"));
    }
    let p = Path::new(path);
    std::fs::write(p, bytes)
        .map_err(|e| CoreError::new(ErrorCode::Io, format!("cannot write {}: {e}", p.display())))?;
    Ok(p.to_path_buf())
}

fn page(doc: &Document, sheet: &EntityId) -> PdfPage {
    let scene = sheet_scene(doc, sheet, None);
    let area = page_area(doc, sheet, &scene);
    let (title, size) = match doc.entities.get(sheet) {
        Some(Entity::Sheet(s)) => (s.name.clone(), s.frame.size()),
        _ => (String::new(), Default::default()),
    };
    PdfPage {
        scene,
        area,
        size_mm: [to_mm(size.x), to_mm(size.y)],
        title,
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportPdfParams {
    /// File to write.
    pub path: String,
    /// Sheets to include, in this order. Omit for all, by page number.
    #[serde(default)]
    pub sheets: Option<Vec<EntityId>>,
    /// Black on white, for printing.
    #[serde(default)]
    pub monochrome: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Exported {
    pub path: String,
    pub pages: usize,
}

fn export_pdf(ctx: &mut Ctx, p: ExportPdfParams) -> Result<Exported, CoreError> {
    let doc = ctx.doc()?;
    let sheets: Vec<EntityId> = match p.sheets {
        Some(list) => {
            if list.is_empty() {
                return Err(invalid("`sheets` is empty"));
            }
            list.into_iter()
                .map(|s| sheet_or_root(doc, Some(s)))
                .collect::<Result<_, _>>()?
        }
        None => {
            let mut all = list_sheets(doc);
            all.sort_by_key(|s| s.page);
            all.into_iter().map(|s| s.id).collect()
        }
    };
    if sheets.is_empty() {
        return Err(invalid("the schematic has no sheets yet"));
    }
    let pages: Vec<PdfPage> = sheets.iter().map(|s| page(doc, s)).collect();
    let meta = PdfMeta {
        title: doc.meta.name.clone(),
        author: String::new(),
        monochrome: p.monochrome,
    };
    let path = write(&p.path, &pdf(&pages, &meta))?;
    Ok(Exported {
        path: path.to_string_lossy().into_owned(),
        pages: pages.len(),
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportSvgParams {
    /// File to write.
    pub path: String,
    /// Sheet to export. Omit for the root sheet.
    #[serde(default)]
    pub sheet: Option<EntityId>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Written {
    pub path: String,
}

fn export_svg(ctx: &mut Ctx, p: ExportSvgParams) -> Result<Written, CoreError> {
    let doc = ctx.doc()?;
    let sheet = sheet_or_root(doc, p.sheet)?;
    let pg = page(doc, &sheet);
    let text = svg(&pg.scene, pg.area, &Theme::light());
    let path = write(&p.path, text.as_bytes())?;
    Ok(Written {
        path: path.to_string_lossy().into_owned(),
    })
}

pub(crate) fn register(r: &mut Registry) {
    r.register(TypedCommand::boxed(
        "export_pdf",
        CommandKind::Query,
        "Write the schematic to a PDF file, one page per sheet with bookmarks; \
         monochrome for printing.",
        export_pdf,
    ));
    r.register(TypedCommand::boxed(
        "export_svg",
        CommandKind::Query,
        "Write one schematic sheet to an SVG file.",
        export_svg,
    ));
}
