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
        check("libraries", libraries),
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

/// Indexes a one-symbol library and finds it: SQLite, FTS5 and the job
/// thread work in this build.
fn libraries() -> Result<String, String> {
    let dir = tempfile::tempdir().map_err(|e| format!("temp dir: {e}"))?;
    let folder = dir.path().join("Selftest.kicad_symdir");
    std::fs::create_dir_all(&folder).map_err(|e| format!("temp dir: {e}"))?;
    std::fs::write(folder.join("R.kicad_sym"), SELFTEST_SYMBOL)
        .map_err(|e| format!("temp dir: {e}"))?;
    let mut e = crate::libraries::engine_with_library(&dir.path().join("data"));
    let mut run = |id: &str, p: Value| {
        e.execute(id, p, Origin::Human)
            .map(|o| o.result)
            .map_err(|err| format!("{id}: {err}"))
    };
    let job = run("library_add_folder", json!({ "path": dir.path() }))?["job_id"].clone();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let status = run("library_job", json!({ "job_id": job }))?;
        match status["state"].as_str() {
            Some("done") => break,
            Some("failed") => return Err(format!("indexing failed: {}", status["error"])),
            _ if std::time::Instant::now() > deadline => {
                return Err("indexing did not finish".into());
            }
            _ => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    let found = run("library_search", json!({ "query": "resistor" }))?;
    if found["hits"][0]["symbol_id"] != "Selftest:R" {
        return Err(format!("search found {}", found["hits"]));
    }
    run("library_get_symbol", json!({ "id": "Selftest:R" }))?;
    Ok("add folder → index → search → symbol".into())
}

const SELFTEST_SYMBOL: &str = r#"(kicad_symbol_lib
	(version 20251024)
	(generator "idraft_selftest")
	(symbol "R"
		(property "Reference" "R" (at 0 0 0) (effects (font (size 1.27 1.27))))
		(property "Description" "Resistor" (at 0 0 0) (hide yes) (effects (font (size 1.27 1.27))))
		(property "ki_keywords" "R res resistor" (at 0 0 0) (hide yes) (effects (font (size 1.27 1.27))))
		(symbol "R_1_1"
			(pin passive line (at 0 3.81 270) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
			(pin passive line (at 0 -3.81 90) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "2" (effects (font (size 1.27 1.27)))))
		)
	)
)
"#;

fn self_hash() -> Result<String, String> {
    let target = idraft_integrity::self_target(crate::platform::bundle_package())
        .map_err(|e| format!("cannot locate own executable: {e}"))?;
    let hash = idraft_integrity::sha256_file(&target.path)
        .map_err(|e| format!("cannot read {}: {e}", target.path.display()))?;
    Ok(format!("{} {}", hash, target.path.display()))
}
