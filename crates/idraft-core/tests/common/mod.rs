#![allow(dead_code)]
pub mod schbuild;
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use serde_json::{Value, json};

pub fn run(e: &mut Engine, id: &str, params: Value) -> Value {
    e.execute(id, params, Origin::Human)
        .unwrap_or_else(|err| panic!("{id} failed: {err}"))
        .result
}

pub fn engine_with_project(name: &str) -> Engine {
    let mut e = Engine::new();
    run(&mut e, "project_new", json!({ "name": name }));
    e
}

pub fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}
pub mod schlib;
