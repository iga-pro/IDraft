mod common;

use common::fixture;
use idraft_core::{Document, ErrorCode, io};

#[test]
fn save_load_roundtrip_unicode_name() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.idraft");
    let doc = Document::new("Плата 测试 ⚡");
    io::save(&doc, &p).unwrap();
    assert_eq!(io::load(&p).unwrap(), doc);
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(text.contains("\"format\": \"idraft-project\""));
    assert!(text.contains("\"format_version\": 2"));
    assert!(text.ends_with('\n'));
}

#[test]
fn save_is_atomic_no_tmp_left() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.idraft");
    io::save(&Document::new("A"), &p).unwrap();
    io::save(&Document::new("B"), &p).unwrap();
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, vec!["a.idraft".to_string()]);
    assert_eq!(io::load(&p).unwrap().meta.name, "B");
}

#[test]
fn save_to_missing_dir_errors() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("missing/sub/a.idraft");
    let err = io::save(&Document::new("A"), &p).unwrap_err();
    assert_eq!(err.code, ErrorCode::Io);
}

#[test]
fn failed_save_keeps_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.idraft");
    io::save(&Document::new("Original"), &p).unwrap();
    // a directory squatting on the temp name makes the write fail
    std::fs::create_dir(dir.path().join("a.idraft.tmp")).unwrap();
    assert!(io::save(&Document::new("New"), &p).is_err());
    assert_eq!(io::load(&p).unwrap().meta.name, "Original");
}

#[test]
fn newer_format_is_format_too_new() {
    assert_eq!(
        io::load(&fixture("newer_format.idraft")).unwrap_err().code,
        ErrorCode::FormatTooNew
    );
}

#[test]
fn not_json_and_wrong_format_are_invalid_file() {
    for f in ["not_json.idraft", "wrong_format.idraft"] {
        assert_eq!(
            io::load(&fixture(f)).unwrap_err().code,
            ErrorCode::InvalidFile,
            "{f}"
        );
    }
}

#[test]
fn v1_fixture_loads() {
    let doc = io::load(&fixture("v1_minimal.idraft")).unwrap();
    assert_eq!(doc.meta.name, "Fixture");
    assert_eq!(doc.meta.id, "0f8fad5b-d9cb-469f-a165-70867728950e");
}

#[test]
fn migrate_v1_keeps_content() {
    let v =
        serde_json::json!({"format":"idraft-project","format_version":1,"meta":{},"entities":{}});
    assert_eq!(io::migrate(v.clone(), 1).unwrap(), v);
}

#[test]
fn migrate_rejects_version_zero() {
    let v = serde_json::json!({});
    assert_eq!(io::migrate(v, 0).unwrap_err().code, ErrorCode::InvalidFile);
}
