//! Builds schematics entity by entity, without the editor's helpers (no
//! automatic junctions or wire splitting), for rule-level tests.

use idraft_core::model::{Document, Entity, EntityId};
use idraft_core::schematic::model::{
    FIELD_SIZE, Field, Frame, HJustify, Junction, Label, LabelKind, LabelShape, LibSymbol,
    SchematicSettings, Sheet, SheetPin, SheetSymbol, SymbolInstance, TitleBlock, Wire,
};
use idraft_core::schematic::units::{Pt, Rot, Transform, mm};

use super::schlib::SchLib;

pub fn p(x: f64, y: f64) -> Pt {
    Pt::new(mm(x), mm(y))
}

/// Builds a schematic entity by entity, without the editor's helpers (no
/// automatic junctions or wire splitting).
pub struct B {
    pub doc: Document,
    pub lib: std::sync::Arc<SchLib>,
    pub root: EntityId,
}

impl B {
    pub fn new() -> B {
        let mut doc = Document::new("T");
        let root = EntityId::new();
        doc.entities
            .insert(root.clone(), Entity::Sheet(sheet("Root", None, 1)));
        doc.entities.insert(
            EntityId::new(),
            Entity::SchematicSettings(SchematicSettings::default()),
        );
        B {
            doc,
            lib: SchLib::new(),
            root,
        }
    }

    pub fn put(&mut self, e: Entity) -> EntityId {
        let id = EntityId::new();
        self.doc.entities.insert(id.clone(), e);
        id
    }

    pub fn lib_copy(&mut self, lib_id: &str) -> EntityId {
        let found = self.doc.entities.iter().find_map(|(id, e)| match e {
            Entity::LibSymbol(l) if l.lib_id == lib_id => Some(id.clone()),
            _ => None,
        });
        found.unwrap_or_else(|| {
            let symbol = self.lib.get(lib_id).unwrap();
            self.put(Entity::LibSymbol(LibSymbol {
                lib_id: lib_id.into(),
                library: lib_id.split_once(':').unwrap().0.into(),
                symbol,
            }))
        })
    }

    /// A part: pin 1 of `Basic:R` is 3.81 mm above `at`, pin 2 below.
    pub fn sym(
        &mut self,
        sheet: &EntityId,
        lib_id: &str,
        reference: &str,
        value: &str,
        at: Pt,
    ) -> EntityId {
        let lib = self.lib_copy(lib_id);
        let field = |key: &str, value: &str| Field {
            key: key.into(),
            value: value.into(),
            at,
            rot: Rot::R0,
            visible: true,
            size: FIELD_SIZE,
            justify: HJustify::Center,
        };
        self.put(Entity::Symbol(SymbolInstance {
            sheet: sheet.clone(),
            lib,
            unit: 1,
            body_style: 1,
            transform: Transform {
                at,
                ..Default::default()
            },
            fields: vec![field("Reference", reference), field("Value", value)],
            in_bom: true,
            on_board: true,
        }))
    }

    pub fn r(&mut self, reference: &str, at: Pt) -> EntityId {
        let root = self.root.clone();
        self.sym(&root, "Basic:R", reference, "10k", at)
    }

    pub fn wire_on(&mut self, sheet: &EntityId, pts: &[Pt]) {
        for w in pts.windows(2) {
            self.put(Entity::Wire(Wire {
                sheet: sheet.clone(),
                a: w[0],
                b: w[1],
            }));
        }
    }

    pub fn wire(&mut self, pts: &[Pt]) {
        let root = self.root.clone();
        self.wire_on(&root, pts);
    }

    pub fn bus_on(&mut self, sheet: &EntityId, a: Pt, b: Pt) {
        self.put(Entity::Bus(Wire {
            sheet: sheet.clone(),
            a,
            b,
        }));
    }

    pub fn junction(&mut self, at: Pt) {
        let sheet = self.root.clone();
        self.put(Entity::Junction(Junction { sheet, at }));
    }

    pub fn label_on(&mut self, sheet: &EntityId, kind: LabelKind, text: &str, at: Pt) -> EntityId {
        self.put(Entity::Label(Label {
            sheet: sheet.clone(),
            kind,
            text: text.into(),
            at,
            rot: Rot::R0,
            shape: LabelShape::Bidirectional,
        }))
    }

    pub fn label(&mut self, kind: LabelKind, text: &str, at: Pt) -> EntityId {
        let root = self.root.clone();
        self.label_on(&root, kind, text, at)
    }

    /// A child sheet of the root with its box at (100, 20), 25.4 × 20.32 mm.
    pub fn child(&mut self, name: &str, pins: &[(&str, Pt)]) -> EntityId {
        let id = self.put(Entity::Sheet(sheet(name, Some(self.root.clone()), 2)));
        self.put(Entity::SheetSymbol(SheetSymbol {
            sheet: self.root.clone(),
            child: id.clone(),
            at: p(100.0, 20.0),
            size: p(25.4, 20.32),
            pins: pins
                .iter()
                .map(|(n, at)| SheetPin {
                    name: n.to_string(),
                    shape: LabelShape::Input,
                    at: *at,
                })
                .collect(),
        }));
        id
    }
}

pub fn sheet(name: &str, parent: Option<EntityId>, page: u32) -> Sheet {
    Sheet {
        name: name.into(),
        frame: Frame::A4,
        title_block: TitleBlock::default(),
        page,
        parent,
    }
}
