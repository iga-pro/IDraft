//! A component library for schematic tests: serves the hand-written symbol
//! fixtures of `idraft-kicad` (`Basic:R`, `Basic:R_Precision`, `Basic:Op`,
//! `Basic:GND`) and the same `GND` as `power:GND`, plus the ERC fixtures
//! (`power:PWR_FLAG`, `power:+3V3`, `Erc:Drv`, `Erc:Reg`).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use idraft_core::engine::Engine;
use idraft_core::library::{
    FootprintDetails, ItemKind, JobId, JobStatus, LibraryApi, LibraryOverview, ModelFetch,
    SearchHit, SearchRequest, SearchResponse, SourceId, SymbolDetails, UnitView,
};
use idraft_core::{CoreError, ErrorCode};
use idraft_kicad::symbol::{Symbol, parse_symbol_file, resolve_extends};
use idraft_kicad::view::symbol_view;

const DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../idraft-kicad/tests/fixtures/symbols"
);

pub struct SchLib {
    symbols: Vec<(String, Symbol)>,
    /// Replacement symbols, to test `sch_update_symbols`.
    pub overrides: Mutex<Vec<(String, Symbol)>>,
}

impl SchLib {
    pub fn new() -> Arc<SchLib> {
        let mut all =
            parse_symbol_file(&std::fs::read_to_string(format!("{DIR}/Basic.kicad_sym")).unwrap())
                .unwrap()
                .symbols;
        all.extend(
            parse_symbol_file(
                &std::fs::read_to_string(format!("{DIR}/Basic.kicad_symdir/Op.kicad_sym")).unwrap(),
            )
            .unwrap()
            .symbols,
        );
        resolve_extends(&mut all);
        let mut symbols: Vec<(String, Symbol)> = all
            .iter()
            .map(|s| (format!("Basic:{}", s.name), s.clone()))
            .collect();
        let gnd = all.iter().find(|s| s.name == "GND").unwrap().clone();
        symbols.push(("power:GND".into(), gnd));
        // Hand-written symbols for ERC: power flag, a power symbol, a driver
        // with an output and a regulator with a power output.
        let erc = parse_symbol_file(
            &std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/erc.kicad_sym"
            ))
            .unwrap(),
        )
        .unwrap()
        .symbols;
        for s in erc {
            let lib = if s.power { "power" } else { "Erc" };
            symbols.push((format!("{lib}:{}", s.name), s));
        }
        Arc::new(SchLib {
            symbols,
            overrides: Mutex::new(Vec::new()),
        })
    }

    pub fn get(&self, id: &str) -> Option<Symbol> {
        if let Some((_, s)) = self.overrides.lock().unwrap().iter().find(|(i, _)| i == id) {
            return Some(s.clone());
        }
        self.symbols
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, s)| s.clone())
    }
}

fn nope() -> CoreError {
    CoreError::new(ErrorCode::NotFound, "not in the test library")
}

impl LibraryApi for SchLib {
    fn list(&self) -> Result<LibraryOverview, CoreError> {
        Ok(LibraryOverview::default())
    }
    fn install_official(&self, _: Option<String>) -> Result<JobId, CoreError> {
        Err(nope())
    }
    fn add_folder(&self, _: PathBuf) -> Result<JobId, CoreError> {
        Err(nope())
    }
    fn refresh(&self, _: Option<SourceId>) -> Result<JobId, CoreError> {
        Err(nope())
    }
    fn remove(&self, _: SourceId) -> Result<(), CoreError> {
        Err(nope())
    }
    fn job(&self, _: JobId) -> Result<JobStatus, CoreError> {
        Err(nope())
    }
    /// Symbols whose name starts with the query's first three letters.
    fn search(&self, q: &SearchRequest) -> Result<SearchResponse, CoreError> {
        let key: String = q.query.to_lowercase().chars().take(3).collect();
        let hits: Vec<SearchHit> = self
            .symbols
            .iter()
            .filter(|(id, _)| {
                let (lib, name) = id.split_once(':').unwrap();
                q.library.as_deref().is_none_or(|l| l == lib)
                    && name.to_lowercase().starts_with(&key)
            })
            .map(|(id, s)| SearchHit {
                kind: ItemKind::Symbol,
                symbol_id: Some(id.clone()),
                footprint_id: None,
                value: None,
                title: s.name.clone(),
                description: String::new(),
                library: id.split_once(':').unwrap().0.into(),
                package: None,
                params: vec![],
            })
            .collect();
        Ok(SearchResponse {
            total: hits.len() as u64,
            hits,
            ..Default::default()
        })
    }
    fn symbol(&self, id: &str) -> Result<SymbolDetails, CoreError> {
        let symbol = self
            .get(id)
            .ok_or_else(|| CoreError::new(ErrorCode::NotFound, format!("symbol {id} not found")))?;
        Ok(SymbolDetails {
            id: id.into(),
            library: id.split_once(':').unwrap().0.into(),
            views: vec![UnitView {
                unit: 1,
                body_style: 1,
                view: symbol_view(&symbol, 1, 1),
            }],
            symbol,
        })
    }
    fn footprint(&self, _: &str) -> Result<FootprintDetails, CoreError> {
        Err(nope())
    }
    fn fetch_model(&self, _: &str) -> Result<ModelFetch, CoreError> {
        Err(nope())
    }
}

/// An engine with the test library and a new project.
pub fn sch_engine() -> (Engine, Arc<SchLib>) {
    let lib = SchLib::new();
    let mut e = Engine::new().with_library(lib.clone());
    super::run(&mut e, "project_new", serde_json::json!({ "name": "Sch" }));
    (e, lib)
}
