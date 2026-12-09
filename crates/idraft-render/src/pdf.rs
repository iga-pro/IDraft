//! PDF output: vector pages with bookmarks, colour or black-and-white.

use pdf_writer::{Content, Finish, Name, Pdf, Rect as PdfRect, Ref, TextStr};

use crate::scene::{Rect, Scene, Theme};
use crate::shape::{Fit, Paint, Seg, color, overlaps, shape};

/// Points per millimetre.
const PT_PER_MM: f64 = 72.0 / 25.4;

/// One page: what to draw and the paper size.
#[derive(Debug, Clone)]
pub struct PdfPage {
    pub scene: Scene,
    /// The part of the scene to fit onto the page.
    pub area: Rect,
    pub size_mm: [f64; 2],
    /// Bookmark text.
    pub title: String,
}

#[derive(Debug, Clone, Default)]
pub struct PdfMeta {
    pub title: String,
    pub author: String,
    /// Black lines on white, for printing.
    pub monochrome: bool,
}

fn rgb(c: [u8; 4]) -> (f32, f32, f32) {
    (
        f32::from(c[0]) / 255.0,
        f32::from(c[1]) / 255.0,
        f32::from(c[2]) / 255.0,
    )
}

fn page_content(page: &PdfPage, mono: bool, theme: &Theme) -> Vec<u8> {
    let (w, h) = (page.size_mm[0] * PT_PER_MM, page.size_mm[1] * PT_PER_MM);
    let fit = Fit::new(&page.area, w, h);
    let mut c = Content::new();
    c.set_line_cap(pdf_writer::types::LineCapStyle::RoundCap);
    c.set_line_join(pdf_writer::types::LineJoinStyle::RoundJoin);
    // PDF's y axis points up.
    let (x, y) = (|v: f64| fit.x(v) as f32, |v: f64| (h - fit.y(v)) as f32);
    for chunk in &page.scene.chunks {
        if !overlaps(&chunk.bbox, &page.area) {
            continue;
        }
        for prim in &chunk.prims {
            let s = shape(prim);
            for seg in &s.segs {
                match *seg {
                    Seg::M(a, b) => {
                        c.move_to(x(a), y(b));
                    }
                    Seg::L(a, b) => {
                        c.line_to(x(a), y(b));
                    }
                    Seg::C(a, b, d, e, f, g) => {
                        c.cubic_to(x(a), y(b), x(d), y(e), x(f), y(g));
                    }
                    Seg::Z => {
                        c.close_path();
                    }
                }
            }
            if let Some(f) = s.fill {
                if mono {
                    c.set_fill_gray(if f == Paint::Body { 1.0 } else { 0.0 });
                } else {
                    let (r, g, b) = rgb(color(theme, s.role, f));
                    c.set_fill_rgb(r, g, b);
                }
            }
            if let Some(sw) = s.stroke {
                if mono {
                    c.set_stroke_gray(0.0);
                } else {
                    let (r, g, b) = rgb(theme.color(s.role));
                    c.set_stroke_rgb(r, g, b);
                }
                c.set_line_width((sw * fit.scale) as f32);
            }
            match (s.fill.is_some(), s.stroke.is_some()) {
                (true, true) => c.fill_nonzero_and_stroke(),
                (true, false) => c.fill_nonzero(),
                (false, true) => c.stroke(),
                (false, false) => c.end_path(),
            };
        }
    }
    c.finish().to_vec()
}

/// A PDF of `pages`, with one bookmark per page.
pub fn pdf(pages: &[PdfPage], meta: &PdfMeta) -> Vec<u8> {
    let theme = Theme::light();
    let mut next = 1;
    let mut alloc = || {
        let r = Ref::new(next);
        next += 1;
        r
    };
    let catalog = alloc();
    let tree = alloc();
    let info = alloc();
    let outline = alloc();
    let ids: Vec<(Ref, Ref, Ref)> = pages.iter().map(|_| (alloc(), alloc(), alloc())).collect();

    let mut doc = Pdf::new();
    doc.catalog(catalog)
        .pages(tree)
        .outlines(outline)
        .pair(Name(b"PageMode"), Name(b"UseOutlines"));
    doc.pages(tree)
        .kids(ids.iter().map(|(p, _, _)| *p))
        .count(pages.len() as i32);
    for (page, (pid, cid, _)) in pages.iter().zip(&ids) {
        let (w, h) = (
            (page.size_mm[0] * PT_PER_MM) as f32,
            (page.size_mm[1] * PT_PER_MM) as f32,
        );
        let mut p = doc.page(*pid);
        p.media_box(PdfRect::new(0.0, 0.0, w, h));
        p.parent(tree);
        p.contents(*cid);
        p.resources();
        p.finish();
        let content = page_content(page, meta.monochrome, &theme);
        doc.stream(*cid, &content);
    }
    if let (Some(first), Some(last)) = (ids.first(), ids.last()) {
        doc.outline(outline)
            .first(first.2)
            .last(last.2)
            .count(pages.len() as i32);
        for (i, (page, (pid, _, oid))) in pages.iter().zip(&ids).enumerate() {
            let mut item = doc.outline_item(*oid);
            item.title(TextStr(&page.title)).parent(outline);
            if i > 0 {
                item.prev(ids[i - 1].2);
            }
            if i + 1 < ids.len() {
                item.next(ids[i + 1].2);
            }
            item.dest().page(*pid).fit();
        }
    } else {
        doc.outline(outline).count(0);
    }
    let mut i = doc.document_info(info);
    i.title(TextStr(&meta.title))
        .author(TextStr(&meta.author))
        .creator(TextStr("IDraft"));
    i.finish();
    doc.finish()
}
