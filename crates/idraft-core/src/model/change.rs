use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::document::{Document, Entity, EntityId, ProjectMeta};
use crate::error::{CoreError, ErrorCode};

/// What a change applies to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Target {
    Meta,
    Entity(EntityId),
}

/// One recorded mutation. `before: None` means insert, `after: None` means remove.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub target: Target,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

fn to_value<T: Serialize>(v: &T) -> Value {
    serde_json::to_value(v).expect("document types always serialize")
}

fn decode<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T, CoreError> {
    serde_json::from_value(v.clone()).map_err(|e| {
        CoreError::new(
            ErrorCode::InvalidFile,
            format!("corrupt history entry: {e}"),
        )
    })
}

impl Document {
    /// The current stored value of `target` (`None`: the entity does not exist).
    pub fn snapshot(&self, target: &Target) -> Option<Value> {
        match target {
            Target::Meta => Some(to_value(&self.meta)),
            Target::Entity(id) => self.entities.get(id).map(to_value),
        }
    }

    /// Applies a recorded change in the given direction.
    pub fn apply(&mut self, change: &Change, dir: Direction) -> Result<(), CoreError> {
        let state = match dir {
            Direction::Forward => &change.after,
            Direction::Backward => &change.before,
        };
        match &change.target {
            Target::Meta => {
                let v = state.as_ref().ok_or_else(|| {
                    CoreError::new(ErrorCode::InvalidFile, "metadata cannot be removed")
                })?;
                self.meta = decode::<ProjectMeta>(v)?;
            }
            Target::Entity(id) => match state {
                Some(v) => {
                    self.entities.insert(id.clone(), decode::<Entity>(v)?);
                }
                None => {
                    self.entities.remove(id);
                }
            },
        }
        Ok(())
    }
}

/// Mutates a document while recording every change for undo/redo.
pub struct Recorder<'a> {
    doc: &'a mut Document,
    changes: Vec<Change>,
}

impl<'a> Recorder<'a> {
    pub fn new(doc: &'a mut Document) -> Self {
        Self {
            doc,
            changes: Vec::new(),
        }
    }

    /// Read-only access to the document being edited.
    pub fn doc(&self) -> &Document {
        self.doc
    }

    pub fn set_meta(&mut self, f: impl FnOnce(&mut ProjectMeta)) {
        let before = to_value(&self.doc.meta);
        f(&mut self.doc.meta);
        let after = to_value(&self.doc.meta);
        if before != after {
            self.changes.push(Change {
                target: Target::Meta,
                before: Some(before),
                after: Some(after),
            });
        }
    }

    pub fn insert(&mut self, e: Entity) -> EntityId {
        let id = EntityId::new();
        let after = to_value(&e);
        self.doc.entities.insert(id.clone(), e);
        self.changes.push(Change {
            target: Target::Entity(id.clone()),
            before: None,
            after: Some(after),
        });
        id
    }

    pub fn update(&mut self, id: &EntityId, f: impl FnOnce(&mut Entity)) -> Result<(), CoreError> {
        let entity = self.doc.entities.get_mut(id).ok_or_else(|| not_found(id))?;
        let before = to_value(entity);
        f(entity);
        let after = to_value(entity);
        if before != after {
            self.changes.push(Change {
                target: Target::Entity(id.clone()),
                before: Some(before),
                after: Some(after),
            });
        }
        Ok(())
    }

    pub fn remove(&mut self, id: &EntityId) -> Result<Entity, CoreError> {
        let entity = self.doc.entities.remove(id).ok_or_else(|| not_found(id))?;
        self.changes.push(Change {
            target: Target::Entity(id.clone()),
            before: Some(to_value(&entity)),
            after: None,
        });
        Ok(entity)
    }

    /// Undoes everything recorded so far, leaving the document as it was.
    pub fn revert(mut self) -> Result<(), CoreError> {
        for c in std::mem::take(&mut self.changes).iter().rev() {
            self.doc.apply(c, Direction::Backward)?;
        }
        Ok(())
    }

    pub fn into_changes(self) -> Vec<Change> {
        self.changes
    }
}

fn not_found(id: &EntityId) -> CoreError {
    CoreError::new(ErrorCode::NotFound, format!("entity {} not found", id.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(text: &str) -> Entity {
        Entity::Note {
            text: text.to_string(),
        }
    }

    fn snapshot(doc: &Document) -> Value {
        serde_json::to_value(doc).unwrap()
    }

    #[test]
    fn recorder_set_meta_records_before_after() {
        let mut doc = Document::new("A");
        let mut rec = Recorder::new(&mut doc);
        rec.set_meta(|m| m.name = "B".into());
        let changes = rec.into_changes();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].target, Target::Meta);
        assert_eq!(changes[0].before.as_ref().unwrap()["name"], "A");
        assert_eq!(changes[0].after.as_ref().unwrap()["name"], "B");
        assert_eq!(doc.meta.name, "B");
    }

    #[test]
    fn insert_update_remove_roundtrip_via_apply_backward() {
        let mut doc = Document::new("A");
        let original = snapshot(&doc);
        let mut rec = Recorder::new(&mut doc);
        let a = rec.insert(note("a"));
        let b = rec.insert(note("b"));
        rec.update(&a, |e| *e = note("a2")).unwrap();
        rec.remove(&b).unwrap();
        rec.set_meta(|m| m.name = "Z".into());
        let changes = rec.into_changes();
        assert_eq!(changes.len(), 5);
        for c in changes.iter().rev() {
            doc.apply(c, Direction::Backward).unwrap();
        }
        assert_eq!(snapshot(&doc), original);
    }

    #[test]
    fn apply_forward_after_backward_restores_state() {
        let mut doc = Document::new("A");
        let mut rec = Recorder::new(&mut doc);
        let a = rec.insert(note("a"));
        rec.update(&a, |e| *e = note("a2")).unwrap();
        let changes = rec.into_changes();
        let after = snapshot(&doc);
        for c in changes.iter().rev() {
            doc.apply(c, Direction::Backward).unwrap();
        }
        for c in &changes {
            doc.apply(c, Direction::Forward).unwrap();
        }
        assert_eq!(snapshot(&doc), after);
        assert_eq!(doc.entities[&a], note("a2"));
    }

    #[test]
    fn update_missing_entity_is_not_found() {
        let mut doc = Document::new("A");
        let mut rec = Recorder::new(&mut doc);
        let err = rec.update(&EntityId::new(), |_| {}).unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);
        let err = rec.remove(&EntityId::new()).unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);
        assert!(rec.into_changes().is_empty());
    }
}
