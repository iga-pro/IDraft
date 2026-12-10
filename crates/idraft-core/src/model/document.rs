use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::schematic::model as sch;

/// Version of the on-disk project format written by this build.
pub const FORMAT_VERSION: u32 = 2;

/// Project-level metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMeta {
    /// UUID v4, stable for the lifetime of the project.
    pub id: String,
    pub name: String,
    /// RFC 3339 UTC timestamp.
    pub created_at: String,
}

/// Identifier of an entity in the document (UUID v4 string).
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(transparent)]
pub struct EntityId(pub String);

impl EntityId {
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }
}

impl Default for EntityId {
    fn default() -> Self {
        Self::new()
    }
}

/// Anything stored in the document besides metadata. Later stages add
/// board objects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Entity {
    /// Test-only entity used to exercise the generic store.
    #[cfg(test)]
    Note {
        text: String,
    },
    Sheet(sch::Sheet),
    SheetSymbol(sch::SheetSymbol),
    LibSymbol(sch::LibSymbol),
    Symbol(sch::SymbolInstance),
    Wire(sch::Wire),
    Bus(sch::Wire),
    Junction(sch::Junction),
    NoConnect(sch::NoConnect),
    BusEntry(sch::BusEntry),
    Label(sch::Label),
    Text(sch::Text),
    SchematicSettings(sch::SchematicSettings),
}

impl Entity {
    /// The sheet this object is drawn on, for objects that live on a sheet.
    pub fn sheet(&self) -> Option<&EntityId> {
        match self {
            Entity::SheetSymbol(e) => Some(&e.sheet),
            Entity::Symbol(e) => Some(&e.sheet),
            Entity::Wire(e) | Entity::Bus(e) => Some(&e.sheet),
            Entity::Junction(e) => Some(&e.sheet),
            Entity::NoConnect(e) => Some(&e.sheet),
            Entity::BusEntry(e) => Some(&e.sheet),
            Entity::Label(e) => Some(&e.sheet),
            Entity::Text(e) => Some(&e.sheet),
            _ => None,
        }
    }

    /// The `type` tag this entity has in files.
    pub fn type_name(&self) -> &'static str {
        match self {
            #[cfg(test)]
            Entity::Note { .. } => "note",
            Entity::Sheet(_) => "sheet",
            Entity::SheetSymbol(_) => "sheet_symbol",
            Entity::LibSymbol(_) => "lib_symbol",
            Entity::Symbol(_) => "symbol",
            Entity::Wire(_) => "wire",
            Entity::Bus(_) => "bus",
            Entity::Junction(_) => "junction",
            Entity::NoConnect(_) => "no_connect",
            Entity::BusEntry(_) => "bus_entry",
            Entity::Label(_) => "label",
            Entity::Text(_) => "text",
            Entity::SchematicSettings(_) => "schematic_settings",
        }
    }
}

/// The whole project: metadata plus the entity store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub meta: ProjectMeta,
    pub entities: BTreeMap<EntityId, Entity>,
}

impl Document {
    pub fn new(name: &str) -> Self {
        let created_at = time::OffsetDateTime::now_utc()
            .replace_nanosecond(0)
            .expect("zero nanoseconds is valid")
            .format(&time::format_description::well_known::Rfc3339)
            .expect("RFC 3339 formatting of a UTC time cannot fail");
        Self {
            meta: ProjectMeta {
                id: uuid::Uuid::new_v4().to_string(),
                name: name.to_string(),
                created_at,
            },
            entities: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_document_has_name_uuid_and_rfc3339_date() {
        let doc = Document::new("Board");
        assert_eq!(doc.meta.name, "Board");
        assert_eq!(doc.meta.id.len(), 36);
        assert!(
            doc.meta.created_at.ends_with('Z'),
            "{}",
            doc.meta.created_at
        );
        assert!(doc.entities.is_empty());
    }
}
