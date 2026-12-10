//! `import_kicad_schematic`: a KiCad `.kicad_sch` hierarchy becomes a new
//! project, as if it had been opened.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use idraft_kicad::schematic::{SchFile, SchLabelKind, SchTitleBlock, parse_schematic};
use idraft_kicad::symbol::{Symbol, resolve_extends};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::project::{refuse_agent_discarding_work, refuse_if_transaction_open};
use crate::engine::{Ctx, ProjectInfo};
use crate::error::{CoreError, ErrorCode};
use crate::model::{Document, Entity, EntityId};
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::geom::{compose_mirror, growth, justify_growing, readable};
use crate::schematic::model::{
    BusEntry, Field, Frame, HJustify, Junction, Label, LabelKind, LabelShape, LibSymbol, NoConnect,
    SchematicSettings, Sheet, SheetPin, SheetSymbol, SymbolInstance, Text, TitleBlock, Wire,
};
use crate::schematic::units::{Mirror, Pt, Rot, Transform, mm};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportParams {
    /// Path to the root `.kicad_sch` of a KiCad 6–10 project. Child sheets
    /// are read from the files its sheets name, relative to it.
    pub path: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ImportResult {
    pub project: ProjectInfo,
    pub report: ImportReport,
}

/// What was imported, and everything that was not.
#[derive(Debug, Default, Serialize, JsonSchema)]
pub struct ImportReport {
    pub sheets: usize,
    pub symbols: usize,
    pub wires: usize,
    pub skipped: Vec<Skipped>,
    /// Sheets used more than once; each use became its own copy.
    pub duplicated_sheets: Vec<DuplicatedSheet>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Skipped {
    /// The file it is in, relative to the root file's folder.
    pub file: String,
    pub kind: String,
    pub count: usize,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct DuplicatedSheet {
    pub file: String,
    pub copies: usize,
}

fn import_kicad_schematic(ctx: &mut Ctx, p: ImportParams) -> Result<ImportResult, CoreError> {
    refuse_if_transaction_open(ctx)?;
    refuse_agent_discarding_work(ctx)?;
    let path = PathBuf::from(&p.path);
    let label = file_name(&path);
    let text = std::fs::read_to_string(&path).map_err(|e| {
        CoreError::new(
            ErrorCode::Io,
            format!("cannot read {}: {e}", path.display()),
        )
    })?;
    let root = parse_schematic(&text)
        .map_err(|e| CoreError::new(ErrorCode::InvalidFile, format!("{label}: {e}")))?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Imported".into());
    let mut imp = Importer::new(Rc::new(root), &name);
    imp.note_file(&label, &imp.root.clone());
    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let root_id = imp.add_sheet(&imp.root.clone(), name.clone(), None, 0);
    let mut ancestors = vec![canonical(&path)];
    imp.fill_sheet(
        &imp.root.clone(),
        &label,
        &dir,
        &root_id,
        &mut vec![],
        &mut ancestors,
    );
    let report = imp.finish();
    ctx.session.doc = Some(imp.doc);
    ctx.session.path = None;
    ctx.session.history.clear();
    Ok(ImportResult {
        project: ctx.session.require_info()?,
        report,
    })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

struct Importer {
    doc: Document,
    root: Rc<SchFile>,
    report: ImportReport,
    /// Parsed child files, by canonical path.
    files: HashMap<PathBuf, Rc<SchFile>>,
    /// Library copies already in the document: embedded name → (symbol, id).
    libs: BTreeMap<String, Vec<(Symbol, EntityId)>>,
    /// Uses of each child file, for the duplicated-sheets report.
    uses: BTreeMap<String, usize>,
    /// Skipped items, merged per (file, kind).
    skipped: BTreeMap<(String, String), (usize, String)>,
    pages: BTreeSet<u32>,
    aliases: BTreeMap<String, Vec<String>>,
}

impl Importer {
    fn new(root: Rc<SchFile>, name: &str) -> Self {
        let mut doc = Document::new(name);
        doc.entities.insert(
            EntityId::new(),
            Entity::SchematicSettings(SchematicSettings::default()),
        );
        Self {
            doc,
            root,
            report: ImportReport::default(),
            files: HashMap::new(),
            libs: BTreeMap::new(),
            uses: BTreeMap::new(),
            skipped: BTreeMap::new(),
            pages: BTreeSet::new(),
            aliases: BTreeMap::new(),
        }
    }

    fn put(&mut self, e: Entity) -> EntityId {
        let id = EntityId::new();
        self.doc.entities.insert(id.clone(), e);
        id
    }

    fn skip(&mut self, file: &str, kind: &str, count: usize, note: impl Into<String>) {
        let e = self
            .skipped
            .entry((file.to_string(), kind.to_string()))
            .or_insert((0, note.into()));
        e.0 += count;
    }

    /// Records a file's own warnings and unsupported items (once per file).
    fn note_file(&mut self, label: &str, f: &SchFile) {
        for w in &f.warnings {
            self.report.warnings.push(format!("{label}: {w}"));
        }
        for s in &f.skipped {
            self.skip(label, &s.kind, s.count, skip_note(&s.kind));
        }
        for (name, members) in &f.bus_aliases {
            match self.aliases.get(name) {
                Some(old) if old != members => self.report.warnings.push(format!(
                    "{label}: bus alias `{name}` differs from an earlier file's; the first one is kept"
                )),
                Some(_) => {}
                None => {
                    self.aliases.insert(name.clone(), members.clone());
                }
            }
        }
        for name in &f.local_power {
            self.report.warnings.push(format!(
                "{label}: power symbol `{name}` is local to its sheet in KiCad; IDraft joins it across sheets"
            ));
        }
    }

    fn add_sheet(
        &mut self,
        f: &SchFile,
        name: String,
        parent: Option<EntityId>,
        page: u32,
    ) -> EntityId {
        let page = if page == 0 || self.pages.contains(&page) {
            self.pages.last().map_or(1, |p| p + 1)
        } else {
            page
        };
        self.pages.insert(page);
        let frame = self.frame(&name, &f.paper);
        self.put(Entity::Sheet(Sheet {
            name,
            frame,
            title_block: title_block(&f.title_block),
            page,
            parent,
        }))
    }

    fn frame(&mut self, sheet: &str, paper: &str) -> Frame {
        let (frame, exact) = match paper {
            "A4" | "" => (Frame::A4, true),
            "A3" => (Frame::A3, true),
            "A2" => (Frame::A2, true),
            "USLetter" => (Frame::Letter, true),
            "A1" | "A0" => (Frame::A2, false),
            "USLedger" | "B" | "C" | "D" | "E" => (Frame::A3, false),
            _ => (Frame::A4, false),
        };
        if !exact {
            self.report.warnings.push(format!(
                "sheet `{sheet}`: paper `{paper}` is not available yet; using {frame:?}"
            ));
        }
        frame
    }

    /// The document's copy of an embedded library symbol; identical copies
    /// from different files are shared.
    fn lib_copy(&mut self, sym: &Symbol) -> EntityId {
        if let Some(found) = self
            .libs
            .get(&sym.name)
            .and_then(|v| v.iter().find(|(s, _)| s == sym))
        {
            return found.1.clone();
        }
        let (library, short) = sym.name.split_once(':').unwrap_or(("", &sym.name));
        let mut symbol = sym.clone();
        symbol.name = short.to_string();
        let id = self.put(Entity::LibSymbol(LibSymbol {
            lib_id: sym.name.clone(),
            library: library.to_string(),
            symbol,
        }));
        self.libs
            .entry(sym.name.clone())
            .or_default()
            .push((sym.clone(), id.clone()));
        id
    }

    /// KiCad 7+ path of a sheet: `/<root uuid>/<sheet uuid>/…`.
    fn path7(&self, chain: &[String]) -> String {
        let mut p = format!("/{}", self.root.uuid.as_deref().unwrap_or(""));
        for u in chain {
            p.push('/');
            p.push_str(u);
        }
        p
    }

    /// Fills `sheet` with the items of `f`, then its child sheets.
    fn fill_sheet(
        &mut self,
        f: &SchFile,
        label: &str,
        dir: &Path,
        sheet: &EntityId,
        chain: &mut Vec<String>,
        ancestors: &mut Vec<PathBuf>,
    ) {
        let path7 = self.path7(chain);
        let path6: String = chain.iter().map(|u| format!("/{u}")).collect();
        let mut lib_symbols = f.lib_symbols.clone();
        resolve_extends(&mut lib_symbols);
        let mut missing_lib = 0;
        let mut simulation = 0;
        for s in &f.symbols {
            let key = s.lib_name.as_deref().unwrap_or(&s.lib_id);
            let Some(sym) = lib_symbols.iter().find(|l| l.name == key) else {
                missing_lib += 1;
                continue;
            };
            let lib = self.lib_copy(sym);
            let found = s
                .instances
                .iter()
                .find(|i| i.path == path7)
                .or_else(|| {
                    let uuid = s.uuid.as_deref()?;
                    let want = format!("{path6}/{uuid}");
                    self.root.symbol_instances.iter().find(|i| i.path == want)
                })
                .map(|i| (i.reference.clone(), i.unit));
            let (reference, unit) = match found {
                Some((r, u)) => (Some(r), u.unwrap_or(s.unit)),
                None => (None, s.unit),
            };
            let rot = rot_of(s.at[2]);
            // KiCad turns first, then mirrors; IDraft mirrors first.
            let (srot, mirror) = compose_mirror(
                rot,
                Mirror::None,
                match s.mirror.as_deref() {
                    Some("x") => Mirror::X,
                    Some("y") => Mirror::Y,
                    _ => Mirror::None,
                },
            );
            let transform = Transform {
                at: Pt::from_mm([s.at[0], s.at[1]]),
                rot: srot,
                mirror,
            };
            let mut fields = Vec::new();
            for p in &s.properties {
                if p.key.starts_with("Sim.") || p.key.starts_with("Spice_") {
                    simulation += 1;
                    continue;
                }
                if p.key.starts_with("ki_") {
                    continue;
                }
                let value = match (&reference, p.key.as_str()) {
                    (Some(r), "Reference") => r.clone(),
                    _ => p.value.clone(),
                };
                let (at, local) = match p.at {
                    Some([x, y, a]) => (Pt::from_mm([x, y]), rot_of(a)),
                    None => (transform.at, Rot::R0),
                };
                let drawn = readable(local.then(rot));
                fields.push(Field {
                    key: p.key.clone(),
                    value,
                    at,
                    rot: drawn,
                    visible: !p.hidden,
                    size: mm(p.size),
                    justify: field_justify(p.justify.as_deref(), local, &transform, drawn),
                });
            }
            self.put(Entity::Symbol(SymbolInstance {
                sheet: sheet.clone(),
                lib,
                unit: unit.max(1),
                body_style: s.body_style.max(1),
                transform,
                fields,
                in_bom: s.in_bom,
                on_board: s.on_board,
            }));
        }
        if missing_lib > 0 {
            self.skip(
                label,
                "symbol_without_library",
                missing_lib,
                "the part's library drawing is missing from the file",
            );
        }
        if simulation > 0 {
            self.skip(label, "simulation", simulation, skip_note("simulation"));
        }
        let pt = Pt::from_mm;
        for [a, b] in &f.wires {
            self.put(Entity::Wire(Wire {
                sheet: sheet.clone(),
                a: pt(*a),
                b: pt(*b),
            }));
        }
        for [a, b] in &f.buses {
            self.put(Entity::Bus(Wire {
                sheet: sheet.clone(),
                a: pt(*a),
                b: pt(*b),
            }));
        }
        for e in &f.bus_entries {
            self.put(Entity::BusEntry(BusEntry {
                sheet: sheet.clone(),
                at: pt(e.at),
                size: pt(e.size),
            }));
        }
        for j in &f.junctions {
            self.put(Entity::Junction(Junction {
                sheet: sheet.clone(),
                at: pt(*j),
            }));
        }
        for n in &f.no_connects {
            self.put(Entity::NoConnect(NoConnect {
                sheet: sheet.clone(),
                at: pt(*n),
            }));
        }
        for l in &f.labels {
            self.put(Entity::Label(Label {
                sheet: sheet.clone(),
                kind: match l.kind {
                    SchLabelKind::Local => LabelKind::Local,
                    SchLabelKind::Global => LabelKind::Global,
                    SchLabelKind::Hierarchical => LabelKind::Hierarchical,
                },
                text: l.text.clone(),
                at: pt([l.at[0], l.at[1]]),
                rot: rot_of(l.at[2]),
                shape: shape_of(&l.shape),
            }));
        }
        for t in &f.texts {
            self.put(Entity::Text(Text {
                sheet: sheet.clone(),
                text: t.text.clone(),
                at: pt([t.at[0], t.at[1]]),
                rot: rot_of(t.at[2]),
                size: mm(t.size),
            }));
        }
        for s in &f.sheets {
            self.child_sheet(s, label, dir, sheet, chain, ancestors, &path7, &path6);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn child_sheet(
        &mut self,
        s: &idraft_kicad::schematic::SchSheet,
        label: &str,
        dir: &Path,
        parent: &EntityId,
        chain: &mut Vec<String>,
        ancestors: &mut Vec<PathBuf>,
        path7: &str,
        path6: &str,
    ) {
        let written = s.file.replace('\\', "/");
        let uuid = s.uuid.clone().unwrap_or_default();
        let page = s
            .instances
            .iter()
            .find(|i| i.path == path7)
            .or_else(|| {
                let want = format!("{path6}/{uuid}");
                self.root.sheet_instances.iter().find(|i| i.path == want)
            })
            .and_then(|i| i.page.trim().parse().ok())
            .unwrap_or(0);
        let file_path = dir.join(&written);
        let key = canonical(&file_path);
        let loaded: Result<Rc<SchFile>, String> = if written.is_empty() {
            Err("the sheet names no file".into())
        } else if ancestors.contains(&key) {
            Err("the sheet contains itself; its copy is left empty".into())
        } else if let Some(f) = self.files.get(&key) {
            Ok(f.clone())
        } else {
            match std::fs::read_to_string(&file_path) {
                Err(e) => Err(format!("cannot read the file: {e}")),
                Ok(text) => match parse_schematic(&text) {
                    Err(e) => Err(format!("cannot read the file: {e}")),
                    Ok(f) => {
                        let f = Rc::new(f);
                        self.note_file(&written, &f);
                        self.files.insert(key.clone(), f.clone());
                        Ok(f)
                    }
                },
            }
        };
        let empty = SchFile::default();
        let child_file = loaded.as_ref().map(|f| f.as_ref()).unwrap_or(&empty);
        let name = if s.name.is_empty() {
            written.clone()
        } else {
            s.name.clone()
        };
        let child = self.add_sheet(child_file, name, Some(parent.clone()), page);
        self.put(Entity::SheetSymbol(SheetSymbol {
            sheet: parent.clone(),
            child: child.clone(),
            at: Pt::from_mm(s.at),
            size: Pt::from_mm(s.size),
            pins: s
                .pins
                .iter()
                .map(|p| SheetPin {
                    name: p.name.clone(),
                    shape: shape_of(&p.shape),
                    at: Pt::from_mm([p.at[0], p.at[1]]),
                })
                .collect(),
        }));
        match loaded {
            Err(note) => {
                let file = if written.is_empty() { label } else { &written };
                self.skip(file, "sheet_file", 1, note);
            }
            Ok(f) => {
                *self.uses.entry(written.clone()).or_default() += 1;
                chain.push(uuid);
                ancestors.push(key);
                let child_dir = file_path.parent().unwrap_or(dir).to_path_buf();
                self.fill_sheet(&f, &written, &child_dir, &child, chain, ancestors);
                ancestors.pop();
                chain.pop();
            }
        }
    }

    fn finish(&mut self) -> ImportReport {
        let aliases = std::mem::take(&mut self.aliases);
        for e in self.doc.entities.values_mut() {
            if let Entity::SchematicSettings(s) = e {
                s.bus_aliases = aliases.clone();
            }
        }
        let mut r = std::mem::take(&mut self.report);
        for e in self.doc.entities.values() {
            match e {
                Entity::Sheet(_) => r.sheets += 1,
                Entity::Symbol(_) => r.symbols += 1,
                Entity::Wire(_) => r.wires += 1,
                _ => {}
            }
        }
        r.skipped = std::mem::take(&mut self.skipped)
            .into_iter()
            .map(|((file, kind), (count, note))| Skipped {
                file,
                kind,
                count,
                note,
            })
            .collect();
        r.duplicated_sheets = self
            .uses
            .iter()
            .filter(|(_, n)| **n > 1)
            .map(|(file, n)| DuplicatedSheet {
                file: file.clone(),
                copies: *n,
            })
            .collect();
        r
    }
}

fn title_block(t: &SchTitleBlock) -> TitleBlock {
    TitleBlock {
        title: t.title.clone(),
        revision: t.rev.clone(),
        date: t.date.clone(),
        author: t.company.clone(),
    }
}

/// KiCad angles are multiples of 90° in schematics; anything else rounds.
/// The alignment of a field as drawn: KiCad justifies it in the symbol's
/// own frame (`SCH_FIELD::IsHorizJustifyFlipped`).
fn field_justify(justify: Option<&str>, local: Rot, t: &Transform, drawn: Rot) -> HJustify {
    let j = match justify {
        Some("left") => HJustify::Left,
        Some("right") => HJustify::Right,
        _ => HJustify::Center,
    };
    justify_growing(
        growth(j, local).map(|d| t.rot.turn(t.mirror.flip(d))),
        drawn,
    )
}

fn rot_of(degrees: f64) -> Rot {
    let quarter = ((degrees / 90.0).round() as i64) * 90;
    Rot::from_degrees(quarter).unwrap_or_default()
}

fn shape_of(shape: &str) -> LabelShape {
    match shape {
        "input" => LabelShape::Input,
        "output" => LabelShape::Output,
        "tri_state" => LabelShape::TriState,
        "passive" => LabelShape::Passive,
        _ => LabelShape::Bidirectional,
    }
}

fn skip_note(kind: &str) -> String {
    match kind {
        "image" => "pictures are not imported",
        "table" => "tables are not imported",
        "text_box" => "framed text boxes are not imported",
        "rule_area" => "rule areas are not imported",
        "directive_label" => "net class directive labels are not imported",
        "graphic" => "drawn lines and shapes are not imported",
        "embedded_files" => "files embedded in the schematic are not imported",
        "simulation" => "simulation fields are not imported",
        _ => "not imported",
    }
    .to_string()
}

pub(crate) fn register(r: &mut Registry) {
    r.register(TypedCommand::boxed(
        "import_kicad_schematic",
        CommandKind::File,
        "Import a KiCad 6–10 schematic (`.kicad_sch` with its child sheets) as a new project. The report lists what could not be imported.",
        import_kicad_schematic,
    ));
}
