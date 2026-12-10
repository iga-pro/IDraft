//! `sch_*` commands for sheets, parts and power symbols.

use std::collections::{BTreeMap, BTreeSet};

use idraft_kicad::symbol::Symbol;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::NoParams;
use crate::engine::Ctx;
use crate::error::{CoreError, ErrorCode};
use crate::library::{ItemKind, SearchRequest};
use crate::model::{Document, Entity, EntityId, Recorder};
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::annotate::reference_on_place;
use crate::schematic::geom::{
    growth, has_body_style_2, justify_growing, pin_points, readable, unit_count,
};
use crate::schematic::model::{
    FIELD_SIZE, Field, Frame, HJustify, LibSymbol, SchematicSettings, Sheet, SheetSymbol,
    SymbolInstance, TitleBlock,
};
use crate::schematic::units::{Mirror, Pt, Rot, Transform, mm};

const MAX_NAME_CHARS: usize = 200;

pub(crate) fn invalid(msg: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::InvalidParams, msg)
}

pub(crate) fn not_found(what: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::NotFound, what)
}

// ---------------------------------------------------------------- helpers

pub(crate) fn root_sheet(doc: &Document) -> Option<EntityId> {
    doc.entities.iter().find_map(|(id, e)| match e {
        Entity::Sheet(s) if s.parent.is_none() => Some(id.clone()),
        _ => None,
    })
}

pub(crate) fn require_sheet<'a>(doc: &'a Document, id: &EntityId) -> Result<&'a Sheet, CoreError> {
    match doc.entities.get(id) {
        Some(Entity::Sheet(s)) => Ok(s),
        Some(e) => Err(invalid(format!(
            "{} is a {}, not a sheet",
            id.0,
            e.type_name()
        ))),
        None => Err(not_found(format!("sheet {} not found", id.0))),
    }
}

pub(crate) fn settings(doc: &Document) -> SchematicSettings {
    doc.entities
        .values()
        .find_map(|e| match e {
            Entity::SchematicSettings(s) => Some(s.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Saves `s` when it differs from the stored settings.
pub(crate) fn store_settings(rec: &mut Recorder, s: &SchematicSettings) -> Result<(), CoreError> {
    let found = rec.doc().entities.iter().find_map(|(id, e)| match e {
        Entity::SchematicSettings(old) => Some((id.clone(), old.clone())),
        _ => None,
    });
    match found {
        Some((_, old)) if old == *s => Ok(()),
        Some((id, _)) => rec.update(&id, |e| *e = Entity::SchematicSettings(s.clone())),
        None => {
            rec.insert(Entity::SchematicSettings(s.clone()));
            Ok(())
        }
    }
}

fn create_root(rec: &mut Recorder, name: &str) -> EntityId {
    let id = rec.insert(Entity::Sheet(Sheet {
        name: name.to_string(),
        frame: Frame::default(),
        title_block: TitleBlock::default(),
        page: 1,
        parent: None,
    }));
    let has_settings = rec
        .doc()
        .entities
        .values()
        .any(|e| matches!(e, Entity::SchematicSettings(_)));
    if !has_settings {
        rec.insert(Entity::SchematicSettings(SchematicSettings::default()));
    }
    id
}

/// The sheet named by `sheet`, or the root sheet («Root», created on first use).
pub(crate) fn target_sheet(
    rec: &mut Recorder,
    sheet: Option<EntityId>,
) -> Result<EntityId, CoreError> {
    match sheet {
        Some(id) => {
            require_sheet(rec.doc(), &id)?;
            Ok(id)
        }
        None => Ok(match root_sheet(rec.doc()) {
            Some(id) => id,
            None => create_root(rec, "Root"),
        }),
    }
}

fn sheet_name(name: &str) -> Result<String, CoreError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(invalid(format!(
            "a sheet name has 1–{MAX_NAME_CHARS} characters"
        )));
    }
    if name.contains('/') {
        return Err(invalid("a sheet name may not contain '/'"));
    }
    Ok(name.to_string())
}

fn check_unique_name(
    doc: &Document,
    parent: Option<&EntityId>,
    name: &str,
    except: Option<&EntityId>,
) -> Result<(), CoreError> {
    let taken = doc.entities.iter().any(|(id, e)| match e {
        Entity::Sheet(s) => Some(id) != except && s.parent.as_ref() == parent && s.name == name,
        _ => false,
    });
    if taken {
        return Err(invalid(format!(
            "a sheet named «{name}» already exists here"
        )));
    }
    Ok(())
}

/// The sheet and every sheet below it.
pub(crate) fn sheet_subtree(doc: &Document, sheet: &EntityId) -> BTreeSet<EntityId> {
    let mut set = BTreeSet::from([sheet.clone()]);
    loop {
        let more: Vec<EntityId> = doc
            .entities
            .iter()
            .filter_map(|(id, e)| match e {
                Entity::Sheet(s)
                    if !set.contains(id) && s.parent.as_ref().is_some_and(|p| set.contains(p)) =>
                {
                    Some(id.clone())
                }
                _ => None,
            })
            .collect();
        if more.is_empty() {
            return set;
        }
        set.extend(more);
    }
}

/// Removes a sheet with its content, its child sheets and its box on the parent.
pub(crate) fn delete_sheet_tree(rec: &mut Recorder, sheet: &EntityId) -> Result<(), CoreError> {
    let tree = sheet_subtree(rec.doc(), sheet);
    let victims: Vec<EntityId> = rec
        .doc()
        .entities
        .iter()
        .filter(|(id, e)| {
            tree.contains(*id)
                || e.sheet().is_some_and(|s| tree.contains(s))
                || matches!(e, Entity::SheetSymbol(b) if tree.contains(&b.child))
        })
        .map(|(id, _)| id.clone())
        .collect();
    for v in victims {
        rec.remove(&v)?;
    }
    Ok(())
}

/// Drops library copies no placed part uses any more.
pub(crate) fn drop_unused_lib_symbols(rec: &mut Recorder) -> Result<(), CoreError> {
    let used: BTreeSet<&EntityId> = rec
        .doc()
        .entities
        .values()
        .filter_map(|e| match e {
            Entity::Symbol(s) => Some(&s.lib),
            _ => None,
        })
        .collect();
    let unused: Vec<EntityId> = rec
        .doc()
        .entities
        .iter()
        .filter(|(id, e)| matches!(e, Entity::LibSymbol(_)) && !used.contains(id))
        .map(|(id, _)| id.clone())
        .collect();
    for id in unused {
        rec.remove(&id)?;
    }
    Ok(())
}

// ----------------------------------------------------------------- sheets

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddSheetParams {
    /// Sheet name, unique among the sheets of the same parent.
    pub name: String,
    /// Parent sheet. Omit to add under the root sheet (in a project without
    /// sheets, the new sheet becomes the root).
    #[serde(default)]
    pub parent: Option<EntityId>,
    /// Top-left corner of the sheet box on the parent sheet, `[x, y]` mm.
    #[serde(default)]
    pub at: Option<Pt>,
    /// Size of the sheet box, `[width, height]` mm.
    #[serde(default)]
    pub size: Option<Pt>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AddSheetResult {
    pub sheet_id: EntityId,
    /// The box that stands for the sheet on its parent (none for the root).
    pub sheet_symbol_id: Option<EntityId>,
}

fn sch_add_sheet(ctx: &mut Ctx, p: AddSheetParams) -> Result<AddSheetResult, CoreError> {
    let name = sheet_name(&p.name)?;
    if let Some(s) = p.size
        && (s.x <= 0 || s.y <= 0)
    {
        return Err(invalid("a sheet box needs a positive width and height"));
    }
    ctx.edit(|rec| {
        let parent = match p.parent {
            Some(id) => {
                require_sheet(rec.doc(), &id)?;
                Some(id)
            }
            None => root_sheet(rec.doc()),
        };
        let Some(parent) = parent else {
            let id = create_root(rec, &name);
            return Ok(AddSheetResult {
                sheet_id: id,
                sheet_symbol_id: None,
            });
        };
        check_unique_name(rec.doc(), Some(&parent), &name, None)?;
        let page = rec
            .doc()
            .entities
            .values()
            .filter_map(|e| match e {
                Entity::Sheet(s) => Some(s.page),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            + 1;
        let boxes = rec
            .doc()
            .entities
            .values()
            .filter(|e| matches!(e, Entity::SheetSymbol(b) if b.sheet == parent))
            .count();
        let id = rec.insert(Entity::Sheet(Sheet {
            name,
            frame: Frame::default(),
            title_block: TitleBlock::default(),
            page,
            parent: Some(parent.clone()),
        }));
        let at =
            p.at.unwrap_or_else(|| Pt::new(mm(20.32 + 30.48 * boxes as f64), mm(20.32)));
        let size = p.size.unwrap_or_else(|| Pt::new(mm(25.4), mm(20.32)));
        let sym = rec.insert(Entity::SheetSymbol(SheetSymbol {
            sheet: parent,
            child: id.clone(),
            at,
            size,
            pins: vec![],
        }));
        Ok(AddSheetResult {
            sheet_id: id,
            sheet_symbol_id: Some(sym),
        })
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenameSheetParams {
    pub sheet: EntityId,
    /// New name, unique among the sheets of the same parent.
    pub name: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Done {}

fn sch_rename_sheet(ctx: &mut Ctx, p: RenameSheetParams) -> Result<Done, CoreError> {
    let name = sheet_name(&p.name)?;
    ctx.edit(|rec| {
        let parent = require_sheet(rec.doc(), &p.sheet)?.parent.clone();
        check_unique_name(rec.doc(), parent.as_ref(), &name, Some(&p.sheet))?;
        rec.update(&p.sheet, |e| {
            if let Entity::Sheet(s) = e {
                s.name = name;
            }
        })?;
        Ok(Done {})
    })
}

/// Title block fields to change; omitted ones stay.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TitleBlockPatch {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSheetParams {
    pub sheet: EntityId,
    /// Paper size of the frame.
    #[serde(default)]
    pub frame: Option<Frame>,
    #[serde(default)]
    pub title_block: Option<TitleBlockPatch>,
}

fn sch_set_sheet(ctx: &mut Ctx, p: SetSheetParams) -> Result<Done, CoreError> {
    ctx.edit(|rec| {
        require_sheet(rec.doc(), &p.sheet)?;
        rec.update(&p.sheet, |e| {
            let Entity::Sheet(s) = e else { return };
            if let Some(f) = p.frame {
                s.frame = f;
            }
            if let Some(t) = p.title_block {
                let tb = &mut s.title_block;
                for (dst, src) in [
                    (&mut tb.title, t.title),
                    (&mut tb.revision, t.revision),
                    (&mut tb.date, t.date),
                    (&mut tb.author, t.author),
                ] {
                    if let Some(v) = src {
                        *dst = v;
                    }
                }
            }
        })?;
        Ok(Done {})
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SheetParam {
    pub sheet: EntityId,
}

fn sch_delete_sheet(ctx: &mut Ctx, p: SheetParam) -> Result<Done, CoreError> {
    ctx.edit(|rec| {
        if require_sheet(rec.doc(), &p.sheet)?.parent.is_none() {
            return Err(invalid("the root sheet cannot be deleted"));
        }
        delete_sheet_tree(rec, &p.sheet)?;
        drop_unused_lib_symbols(rec)?;
        Ok(Done {})
    })
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SheetInfo {
    pub id: EntityId,
    pub name: String,
    pub page: u32,
    pub parent: Option<EntityId>,
    /// 0 for the root sheet.
    pub depth: u32,
    pub frame: Frame,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SheetList {
    /// Root first, then each sheet followed by its children (by page).
    pub sheets: Vec<SheetInfo>,
}

pub(crate) fn list_sheets(doc: &Document) -> Vec<SheetInfo> {
    fn walk(doc: &Document, parent: Option<&EntityId>, depth: u32, out: &mut Vec<SheetInfo>) {
        let mut kids: Vec<(&EntityId, &Sheet)> = doc
            .entities
            .iter()
            .filter_map(|(id, e)| match e {
                Entity::Sheet(s) if s.parent.as_ref() == parent => Some((id, s)),
                _ => None,
            })
            .collect();
        kids.sort_by_key(|(id, s)| (s.page, (*id).clone()));
        for (id, s) in kids {
            out.push(SheetInfo {
                id: id.clone(),
                name: s.name.clone(),
                page: s.page,
                parent: s.parent.clone(),
                depth,
                frame: s.frame,
            });
            walk(doc, Some(id), depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(doc, None, 0, &mut out);
    out
}

fn sch_list_sheets(ctx: &mut Ctx, _: NoParams) -> Result<SheetList, CoreError> {
    Ok(SheetList {
        sheets: list_sheets(ctx.doc()?),
    })
}

// ------------------------------------------------------------------ parts

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddSymbolParams {
    /// Library symbol, `Library:Name` (from `library_search`).
    pub lib_id: String,
    /// Sheet to place on. Omit for the root sheet.
    #[serde(default)]
    pub sheet: Option<EntityId>,
    /// The symbol's origin, `[x, y]` mm, y down.
    pub at: Pt,
    /// 0, 90, 180 or 270 degrees, counter-clockwise.
    #[serde(default)]
    pub rotation: Rot,
    /// Mirror before rotating: `x` flips up/down, `y` left/right.
    #[serde(default)]
    pub mirror: Mirror,
    /// Unit of a multi-unit part, 1 = A. Default 1.
    #[serde(default)]
    pub unit: Option<u32>,
    /// 1 normal, 2 De Morgan (when the symbol has one). Default 1.
    #[serde(default)]
    pub body_style: Option<u32>,
    /// Field values to set or add, e.g. `{"Value": "10k", "Footprint": "Resistor_SMD:R_0603_1608Metric"}`.
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PinInfo {
    pub number: String,
    pub name: String,
    /// KiCad electrical type: `input`, `output`, `passive`, `power_in`, …
    pub electrical: String,
    /// Connection point, `[x, y]` mm: start wires here.
    pub at: Pt,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlacedSymbol {
    pub id: EntityId,
    /// `R?` until the part is annotated.
    pub reference: String,
    pub pins: Vec<PinInfo>,
}

pub(crate) fn pin_infos(inst: &SymbolInstance, lib: &LibSymbol) -> Vec<PinInfo> {
    let pins = lib.symbol.units.iter().flat_map(|u| {
        u.pins.iter().filter(move |_| {
            crate::schematic::geom::unit_matches(u.unit, u.body_style, inst.unit, inst.body_style)
        })
    });
    pins.zip(pin_points(inst, lib))
        .map(|(pin, (_, at))| PinInfo {
            number: pin.number.clone(),
            name: pin.name.clone(),
            electrical: pin.electrical.clone(),
            at,
        })
        .collect()
}

/// Fields of a new part: the library's properties (not `ki_*`), placed as
/// in the library, with the reference `<prefix>?`.
fn initial_fields(sym: &Symbol, t: &Transform) -> Vec<Field> {
    sym.properties
        .iter()
        .filter(|p| !p.key.starts_with("ki_"))
        .map(|p| {
            let (at, local) = match p.at {
                Some([x, y, a]) => (
                    t.apply_lib([x, y]),
                    Rot::from_degrees(a.round() as i64).unwrap_or_default(),
                ),
                None => (t.at, Rot::R0),
            };
            let drawn = readable(local.then(t.rot));
            let justify = match p.justify.as_deref() {
                Some("left") => HJustify::Left,
                Some("right") => HJustify::Right,
                _ => HJustify::Center,
            };
            let value = if p.key == "Reference" {
                format!("{}?", p.value.trim_end_matches('?'))
            } else {
                p.value.clone()
            };
            Field {
                key: p.key.clone(),
                value,
                at,
                rot: drawn,
                visible: !p.hidden,
                size: mm(p.size),
                justify: justify_growing(
                    growth(justify, local).map(|d| t.rot.turn(t.mirror.flip(d))),
                    drawn,
                ),
            }
        })
        .collect()
}

/// Sets a field's value, adding a hidden field at `at` when it is new.
pub(crate) fn set_field(fields: &mut Vec<Field>, key: &str, value: String, at: Pt) {
    match fields.iter_mut().find(|f| f.key == key) {
        Some(f) => f.value = value,
        None => fields.push(Field {
            key: key.to_string(),
            value,
            at,
            rot: Rot::R0,
            visible: false,
            size: FIELD_SIZE,
            justify: HJustify::Center,
        }),
    }
}

fn existing_copy(doc: &Document, lib_id: &str) -> Option<(EntityId, LibSymbol)> {
    doc.entities.iter().find_map(|(id, e)| match e {
        Entity::LibSymbol(l) if l.lib_id == lib_id => Some((id.clone(), l.clone())),
        _ => None,
    })
}

/// Places a part. `fetched` is the library's symbol when the project has
/// no copy of `lib_id` yet.
fn place(
    ctx: &mut Ctx,
    p: AddSymbolParams,
    fetched: Option<LibSymbol>,
) -> Result<PlacedSymbol, CoreError> {
    let copy = match existing_copy(ctx.doc()?, &p.lib_id) {
        Some((_, l)) => l,
        None => fetched
            .clone()
            .ok_or_else(|| not_found(format!("symbol {} not found", p.lib_id)))?,
    };
    let unit = p.unit.unwrap_or(1);
    let units = unit_count(&copy.symbol);
    if unit == 0 || unit > units {
        return Err(invalid(format!("{} has units 1–{units}", p.lib_id)));
    }
    let style = p.body_style.unwrap_or(1);
    if !(style == 1 || style == 2 && has_body_style_2(&copy.symbol)) {
        return Err(invalid(format!(
            "{} has no body style {style} (1 is normal{})",
            p.lib_id,
            if has_body_style_2(&copy.symbol) {
                ", 2 is De Morgan"
            } else {
                ""
            }
        )));
    }
    ctx.edit(|rec| {
        let sheet = target_sheet(rec, p.sheet)?;
        let lib = match existing_copy(rec.doc(), &p.lib_id) {
            Some((id, _)) => id,
            None => rec.insert(Entity::LibSymbol(copy.clone())),
        };
        let transform = Transform {
            at: p.at,
            rot: p.rotation,
            mirror: p.mirror,
        };
        let mut fields = initial_fields(&copy.symbol, &transform);
        for (k, v) in p.properties {
            set_field(&mut fields, &k, v, transform.at);
        }
        let mut inst = SymbolInstance {
            sheet,
            lib,
            unit,
            body_style: style,
            transform,
            fields,
            in_bom: copy.symbol.in_bom,
            on_board: copy.symbol.on_board,
        };
        let doc = rec.doc();
        if let Some(r) = reference_on_place(doc, &settings(doc).annotation, &inst) {
            set_field(&mut inst.fields, "Reference", r, inst.transform.at);
        }
        let pins = pin_infos(&inst, &copy);
        let reference = inst.reference().to_string();
        let id = rec.insert(Entity::Symbol(inst));
        Ok(PlacedSymbol {
            id,
            reference,
            pins,
        })
    })
}

fn fetch(ctx: &Ctx, lib_id: &str) -> Result<Option<LibSymbol>, CoreError> {
    if existing_copy(ctx.doc()?, lib_id).is_some() {
        return Ok(None);
    }
    let d = ctx.library()?.symbol(lib_id)?;
    Ok(Some(LibSymbol {
        lib_id: lib_id.to_string(),
        library: d.library,
        symbol: d.symbol,
    }))
}

fn sch_add_symbol(ctx: &mut Ctx, p: AddSymbolParams) -> Result<PlacedSymbol, CoreError> {
    let fetched = fetch(ctx, &p.lib_id)?;
    place(ctx, p, fetched)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddPowerParams {
    /// Power net name as in KiCad's `power` library: `GND`, `+3V3`, `+5V`, `VBUS`, …
    pub name: String,
    #[serde(default)]
    pub sheet: Option<EntityId>,
    /// `[x, y]` mm.
    pub at: Pt,
    /// 0, 90, 180 or 270 degrees.
    #[serde(default)]
    pub rotation: Rot,
}

fn power_suggestions(ctx: &Ctx, name: &str) -> Vec<String> {
    let Ok(lib) = ctx.library() else {
        return vec![];
    };
    let short: String = name.chars().take(3).collect();
    for q in [name.to_string(), short] {
        if q.is_empty() {
            continue;
        }
        let req = SearchRequest {
            query: q,
            kind: Some(ItemKind::Symbol),
            library: Some("power".into()),
            limit: Some(8),
            ..Default::default()
        };
        if let Ok(r) = lib.search(&req) {
            let ids: Vec<String> = r.hits.into_iter().filter_map(|h| h.symbol_id).collect();
            if !ids.is_empty() {
                return ids;
            }
        }
    }
    vec![]
}

fn sch_add_power(ctx: &mut Ctx, p: AddPowerParams) -> Result<PlacedSymbol, CoreError> {
    let name = p.name.trim().to_string();
    if name.is_empty() {
        return Err(invalid("name the power net, e.g. GND or +3V3"));
    }
    let lib_id = format!("power:{name}");
    let fetched = match fetch(ctx, &lib_id) {
        Ok(f) => f,
        Err(e) if e.code == ErrorCode::NotFound => {
            let close = power_suggestions(ctx, &name);
            let hint = if close.is_empty() {
                "find one with library_search in the `power` library".to_string()
            } else {
                format!("close names: {}", close.join(", "))
            };
            return Err(not_found(format!("no power symbol {lib_id}; {hint}")));
        }
        Err(e) => return Err(e),
    };
    place(
        ctx,
        AddSymbolParams {
            lib_id,
            sheet: p.sheet,
            at: p.at,
            rotation: p.rotation,
            mirror: Mirror::None,
            unit: None,
            body_style: None,
            properties: BTreeMap::new(),
        },
        fetched,
    )
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetPropertyParams {
    /// A placed part.
    pub id: EntityId,
    /// Field name: `Reference`, `Value`, `Footprint`, `Datasheet`, or any other.
    pub key: String,
    pub value: String,
    /// Show the field on the sheet. New fields are hidden unless set.
    #[serde(default)]
    pub visible: Option<bool>,
    /// Where the field's text goes, `[x, y]` mm.
    #[serde(default)]
    pub at: Option<Pt>,
}

fn sch_set_property(ctx: &mut Ctx, p: SetPropertyParams) -> Result<Done, CoreError> {
    let key = p.key.trim().to_string();
    if key.is_empty() {
        return Err(invalid("the field needs a name"));
    }
    ctx.edit(|rec| {
        let origin = match rec.doc().entities.get(&p.id) {
            Some(Entity::Symbol(s)) => s.transform.at,
            Some(e) => {
                return Err(invalid(format!(
                    "{} is a {}, not a part",
                    p.id.0,
                    e.type_name()
                )));
            }
            None => return Err(not_found(format!("part {} not found", p.id.0))),
        };
        rec.update(&p.id, |e| {
            let Entity::Symbol(s) = e else { return };
            set_field(&mut s.fields, &key, p.value, p.at.unwrap_or(origin));
            let f = s
                .fields
                .iter_mut()
                .find(|f| f.key == key)
                .expect("just set");
            if let Some(v) = p.visible {
                f.visible = v;
            }
            if let Some(at) = p.at {
                f.at = at;
            }
        })?;
        Ok(Done {})
    })
}

// ---------------------------------------------------------- update symbols

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateSymbolsParams {
    /// Only these library symbols. Omit for all used in the project.
    #[serde(default)]
    pub lib_ids: Option<Vec<String>>,
    /// `false`: only report the differences. `true`: replace the project's
    /// copies; placed parts keep their fields and positions.
    pub apply: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SymbolDiff {
    pub lib_id: String,
    pub changed: bool,
    /// The library no longer has this symbol (the project's copy stays).
    pub missing: bool,
    pub pins_added: Vec<String>,
    pub pins_removed: Vec<String>,
    pub graphics_changed: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UpdateReport {
    pub symbols: Vec<SymbolDiff>,
}

fn pin_numbers(s: &Symbol) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in s.units.iter().flat_map(|u| &u.pins) {
        if !out.contains(&p.number) {
            out.push(p.number.clone());
        }
    }
    out
}

fn diff(lib_id: &str, old: &Symbol, new: &Symbol) -> SymbolDiff {
    let (a, b) = (pin_numbers(old), pin_numbers(new));
    let graphics = |s: &Symbol| {
        s.units
            .iter()
            .map(|u| (u.unit, u.body_style, u.graphics.clone()))
            .collect::<Vec<_>>()
    };
    SymbolDiff {
        lib_id: lib_id.to_string(),
        changed: old != new,
        missing: false,
        pins_added: b.iter().filter(|n| !a.contains(n)).cloned().collect(),
        pins_removed: a.iter().filter(|n| !b.contains(n)).cloned().collect(),
        graphics_changed: graphics(old) != graphics(new),
    }
}

fn sch_update_symbols(ctx: &mut Ctx, p: UpdateSymbolsParams) -> Result<UpdateReport, CoreError> {
    let copies: Vec<(EntityId, LibSymbol)> = ctx
        .doc()?
        .entities
        .iter()
        .filter_map(|(id, e)| match e {
            Entity::LibSymbol(l) => Some((id.clone(), l.clone())),
            _ => None,
        })
        .filter(|(_, l)| p.lib_ids.as_ref().is_none_or(|ids| ids.contains(&l.lib_id)))
        .collect();
    if let Some(ids) = &p.lib_ids
        && let Some(unused) = ids
            .iter()
            .find(|i| !copies.iter().any(|(_, l)| &l.lib_id == *i))
    {
        return Err(invalid(format!("{unused} is not used in this project")));
    }
    let lib = ctx.library()?;
    let mut report = Vec::new();
    let mut replace = Vec::new();
    for (id, copy) in &copies {
        match lib.symbol(&copy.lib_id) {
            Ok(d) => {
                let dd = diff(&copy.lib_id, &copy.symbol, &d.symbol);
                if dd.changed {
                    replace.push((id.clone(), d.library, d.symbol));
                }
                report.push(dd);
            }
            Err(e) if e.code == ErrorCode::NotFound => report.push(SymbolDiff {
                lib_id: copy.lib_id.clone(),
                changed: false,
                missing: true,
                pins_added: vec![],
                pins_removed: vec![],
                graphics_changed: false,
            }),
            Err(e) => return Err(e),
        }
    }
    if p.apply {
        ctx.edit(|rec| {
            for (id, library, symbol) in replace {
                rec.update(&id, |e| {
                    if let Entity::LibSymbol(l) = e {
                        l.library = library;
                        l.symbol = symbol;
                    }
                })?;
            }
            Ok(())
        })?;
    }
    Ok(UpdateReport { symbols: report })
}

pub(crate) fn register(r: &mut Registry) {
    use CommandKind::{Mutating, Query};
    r.register(TypedCommand::boxed(
        "sch_add_sheet",
        Mutating,
        "Add a sheet under `parent` (default: the root sheet) with its box on the parent sheet. In a project without sheets this creates the root sheet.",
        sch_add_sheet,
    ));
    r.register(TypedCommand::boxed(
        "sch_rename_sheet",
        Mutating,
        "Rename a sheet.",
        sch_rename_sheet,
    ));
    r.register(TypedCommand::boxed(
        "sch_set_sheet",
        Mutating,
        "Change a sheet's paper size and title block.",
        sch_set_sheet,
    ));
    r.register(TypedCommand::boxed(
        "sch_delete_sheet",
        Mutating,
        "Delete a sheet with everything on it, its child sheets and its box on the parent sheet. The root sheet cannot be deleted.",
        sch_delete_sheet,
    ));
    r.register(TypedCommand::boxed(
        "sch_list_sheets",
        Query,
        "List the schematic's sheets as a tree (root first).",
        sch_list_sheets,
    ));
    r.register(TypedCommand::boxed(
        "sch_add_symbol",
        Mutating,
        "Place a part from the component library. Returns its pins' connection points, where wires start.",
        sch_add_symbol,
    ));
    r.register(TypedCommand::boxed(
        "sch_add_power",
        Mutating,
        "Place a power symbol (GND, +3V3, …) from KiCad's `power` library; all power symbols with the same name are one net.",
        sch_add_power,
    ));
    r.register(TypedCommand::boxed(
        "sch_set_property",
        Mutating,
        "Set a field of a placed part (Value, Footprint, Reference, MPN, …).",
        sch_set_property,
    ));
    r.register(TypedCommand::boxed(
        "sch_update_symbols",
        Mutating,
        "Compare the project's copies of library symbols with the libraries; with `apply: true` replace them.",
        sch_update_symbols,
    ));
}
