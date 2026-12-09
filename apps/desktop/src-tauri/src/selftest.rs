//! `idraft --selftest`: checks that this installation works.

use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub struct CheckResult {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

const LOCALES: [(&str, &str); 3] = [
    ("en", include_str!("../../src/i18n/locales/en.json")),
    ("ru", include_str!("../../src/i18n/locales/ru.json")),
    ("zh-CN", include_str!("../../src/i18n/locales/zh-CN.json")),
];

pub fn run() -> Vec<CheckResult> {
    vec![
        check("registry", registry),
        check("translations", translations),
        check("roundtrip", roundtrip),
        check("self_hash", self_hash),
    ]
}

fn check(name: &'static str, f: fn() -> Result<String, String>) -> CheckResult {
    match f() {
        Ok(detail) => CheckResult {
            name,
            ok: true,
            detail,
        },
        Err(detail) => CheckResult {
            name,
            ok: false,
            detail,
        },
    }
}

fn registry() -> Result<String, String> {
    let cmds = Engine::new().commands();
    for c in &cmds {
        if !c.params_schema.is_object() || !c.result_schema.is_object() {
            return Err(format!("{} has an invalid schema", c.id));
        }
        if c.description.is_empty() {
            return Err(format!("{} has no description", c.id));
        }
    }
    Ok(format!("{} commands", cmds.len()))
}

/// Every command needs `commands.<id>.title` and `.description` in every locale.
pub fn missing_translations(ids: &[&str]) -> Vec<String> {
    let mut missing = Vec::new();
    for (lang, text) in LOCALES {
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        for id in ids {
            let entry = &v["commands"][id];
            let ok = ["title", "description"]
                .iter()
                .all(|k| entry[k].as_str().is_some_and(|s| !s.trim().is_empty()));
            if !ok {
                missing.push(format!("{lang}: commands.{id}"));
            }
        }
    }
    missing
}

/// Every core error code needs `errors.<code>` in every locale.
pub fn missing_error_translations(codes: &[&str]) -> Vec<String> {
    let mut missing = Vec::new();
    for (lang, text) in LOCALES {
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        for code in codes {
            if !v["errors"][code]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())
            {
                missing.push(format!("{lang}: errors.{code}"));
            }
        }
    }
    missing
}

fn translations() -> Result<String, String> {
    let cmds = Engine::new().commands();
    let ids: Vec<&str> = cmds.iter().map(|c| c.id).collect();
    let codes: Vec<&str> = idraft_core::ErrorCode::ALL
        .iter()
        .map(|c| c.as_str())
        .collect();
    let mut missing = missing_translations(&ids);
    missing.extend(missing_error_translations(&codes));
    if missing.is_empty() {
        Ok(format!("{} languages", LOCALES.len()))
    } else {
        Err(format!("missing {}", missing.join(", ")))
    }
}

fn roundtrip() -> Result<String, String> {
    let dir = tempfile::tempdir().map_err(|e| format!("temp dir: {e}"))?;
    let path = dir.path().join("selftest.idraft");
    let mut e = Engine::new();
    let mut run = |id: &str, p: Value| {
        e.execute(id, p, Origin::Human)
            .map(|o| o.result)
            .map_err(|err| format!("{id}: {err}"))
    };
    run("project_new", json!({ "name": "Selftest" }))?;
    run("project_set_name", json!({ "name": "Проверка ✓" }))?;
    run("undo", json!({}))?;
    run("redo", json!({}))?;
    run("project_save", json!({ "path": path }))?;
    let info = run("project_open", json!({ "path": path }))?;
    if info["name"] != "Проверка ✓" {
        return Err(format!("reopened project has name {}", info["name"]));
    }
    Ok("new → rename → undo → redo → save → open".into())
}

fn self_hash() -> Result<String, String> {
    let target = idraft_integrity::self_target(crate::platform::bundle_package())
        .map_err(|e| format!("cannot locate own executable: {e}"))?;
    let hash = idraft_integrity::sha256_file(&target.path)
        .map_err(|e| format!("cannot read {}: {e}", target.path.display()))?;
    Ok(format!("{} {}", hash, target.path.display()))
}
