use idraft_core::history::{History, Origin};
use idraft_core::{Change, Document, ErrorCode, Recorder};

fn rename(doc: &mut Document, name: &str) -> Vec<Change> {
    let mut rec = Recorder::new(doc);
    rec.set_meta(|m| m.name = name.to_string());
    rec.into_changes()
}

fn setup() -> (Document, History) {
    (Document::new("A"), History::default())
}

#[test]
fn single_change_undo_redo() {
    let (mut doc, mut h) = setup();
    let c = rename(&mut doc, "B");
    h.record("Rename", Origin::Human, c);
    assert!(h.can_undo());
    assert_eq!(h.undo_label(), Some("Rename"));
    let t = h.undo(&mut doc).unwrap();
    assert_eq!(t.label, "Rename");
    assert_eq!(doc.meta.name, "A");
    assert!(h.can_redo());
    h.redo(&mut doc).unwrap();
    assert_eq!(doc.meta.name, "B");
    assert_eq!(h.undo(&mut doc).map(|t| t.label.clone()).unwrap(), "Rename");
    assert_eq!(h.undo(&mut doc).unwrap_err().code, ErrorCode::NothingToUndo);
}

#[test]
fn redo_with_nothing_errors() {
    let (mut doc, mut h) = setup();
    assert_eq!(h.redo(&mut doc).unwrap_err().code, ErrorCode::NothingToRedo);
}

#[test]
fn empty_change_list_is_not_recorded() {
    let (_doc, mut h) = setup();
    h.record("Nothing", Origin::Human, vec![]);
    assert!(!h.can_undo());
}

#[test]
fn new_change_clears_redo() {
    let (mut doc, mut h) = setup();
    let c = rename(&mut doc, "B");
    h.record("1", Origin::Human, c);
    h.undo(&mut doc).unwrap();
    let c = rename(&mut doc, "C");
    h.record("2", Origin::Human, c);
    assert!(!h.can_redo());
    assert_eq!(h.redo_label(), None);
}

#[test]
fn transaction_groups_into_one_undo_step() {
    let (mut doc, mut h) = setup();
    h.begin("Batch", Origin::Human).unwrap();
    let c = rename(&mut doc, "B");
    h.record("1", Origin::Human, c);
    let c = rename(&mut doc, "C");
    h.record("2", Origin::Human, c);
    assert!(h.transaction_open());
    h.commit().unwrap();
    assert!(!h.transaction_open());
    assert_eq!(h.undo_label(), Some("Batch"));
    h.undo(&mut doc).unwrap();
    assert_eq!(doc.meta.name, "A");
    assert!(!h.can_undo());
    h.redo(&mut doc).unwrap();
    assert_eq!(doc.meta.name, "C");
}

#[test]
fn empty_transaction_is_dropped() {
    let (_doc, mut h) = setup();
    h.begin("Empty", Origin::Human).unwrap();
    h.commit().unwrap();
    assert!(!h.can_undo());
}

#[test]
fn rollback_restores_document_and_records_nothing() {
    let (mut doc, mut h) = setup();
    h.begin("Batch", Origin::Human).unwrap();
    let c = rename(&mut doc, "B");
    h.record("1", Origin::Human, c);
    let c = rename(&mut doc, "C");
    h.record("2", Origin::Human, c);
    h.rollback(&mut doc).unwrap();
    assert_eq!(doc.meta.name, "A");
    assert!(!h.can_undo());
    assert!(!h.transaction_open());
}

#[test]
fn rollback_without_begin_fails() {
    let (mut doc, mut h) = setup();
    assert_eq!(
        h.rollback(&mut doc).unwrap_err().code,
        ErrorCode::NoTransaction
    );
}

#[test]
fn undo_refused_while_transaction_open() {
    let (mut doc, mut h) = setup();
    let c = rename(&mut doc, "B");
    h.record("1", Origin::Human, c);
    h.begin("Batch", Origin::Human).unwrap();
    assert_eq!(
        h.undo(&mut doc).unwrap_err().code,
        ErrorCode::TransactionOpen
    );
    assert_eq!(
        h.redo(&mut doc).unwrap_err().code,
        ErrorCode::TransactionOpen
    );
    assert_eq!(doc.meta.name, "B");
}

#[test]
fn begin_twice_fails() {
    let (_doc, mut h) = setup();
    h.begin("1", Origin::Human).unwrap();
    assert_eq!(
        h.begin("2", Origin::Human).unwrap_err().code,
        ErrorCode::TransactionOpen
    );
}

#[test]
fn commit_without_begin_fails() {
    let (_doc, mut h) = setup();
    assert_eq!(h.commit().unwrap_err().code, ErrorCode::NoTransaction);
}

#[test]
fn dirty_tracks_saved_position() {
    let (mut doc, mut h) = setup();
    assert!(!h.is_dirty());
    let c = rename(&mut doc, "B");
    h.record("1", Origin::Human, c);
    assert!(h.is_dirty());
    h.mark_saved();
    assert!(!h.is_dirty());
    h.undo(&mut doc).unwrap();
    assert!(h.is_dirty());
    h.redo(&mut doc).unwrap();
    assert!(!h.is_dirty());
}

#[test]
fn saved_state_dropped_from_redo_stays_dirty() {
    let (mut doc, mut h) = setup();
    let c = rename(&mut doc, "B");
    h.record("1", Origin::Human, c);
    h.mark_saved();
    h.undo(&mut doc).unwrap();
    let c = rename(&mut doc, "C");
    h.record("2", Origin::Human, c);
    assert!(h.is_dirty());
    h.undo(&mut doc).unwrap();
    assert!(h.is_dirty(), "the saved state no longer exists in history");
}

#[test]
fn origin_preserved_in_transaction() {
    let (mut doc, mut h) = setup();
    let agent = Origin::Agent {
        session: "s1".into(),
    };
    h.begin("Agent work", agent.clone()).unwrap();
    let c = rename(&mut doc, "B");
    h.record("1", Origin::Human, c);
    h.commit().unwrap();
    let t = h.undo(&mut doc).unwrap();
    assert_eq!(t.origin, agent);
}

#[test]
fn clear_resets_everything() {
    let (mut doc, mut h) = setup();
    let c = rename(&mut doc, "B");
    h.record("1", Origin::Human, c);
    h.begin("x", Origin::Human).unwrap();
    h.clear();
    assert!(!h.can_undo() && !h.can_redo() && !h.transaction_open() && !h.is_dirty());
}
