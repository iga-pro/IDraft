# IDraft Stage 3 «Component libraries» Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A person or an agent gets KiCad symbols and footprints into IDraft (official KiCad 10.0.8 download, an installed KiCad, or their own folder), searches them by text and by parameters ("резистор 10к 0603" → `Device:R` + `Resistor_SMD:R_0603_1608Metric` + 10k), previews symbol and footprint, and downloads a footprint's 3D model on demand.

**Architecture:** New pure crate `crates/idraft-kicad` reads KiCad S-expressions into typed `Symbol`/`Footprint` models and flat preview geometry (`View`). New crate `crates/idraft-library` keeps a SQLite (FTS5) index in the app data dir, runs import/download jobs on a worker thread, parses queries and implements the core trait `LibraryApi`. `idraft-core` gains two command kinds (`library`, `library_query`) and ten `library_*` commands that reach the library through `Ctx::library()`; MCP tools and palette entries come from the registry as before. The desktop UI gets a side rail with a «Библиотеки» view and a Settings section.

**Tech Stack:** Rust 1.97 / edition 2024; `rusqlite` (feature `bundled`, FTS5 included), `flate2`, `tar`, `reqwest` (features `blocking`, `rustls-tls-native-roots`, default features off), `schemars` 1; React 19 + Zustand + i18next as before.

**Spec:** `docs/superpowers/specs/2026-12-09-stage3-libraries-design.md` (sections 1–15).

## Global Constraints

- All stage 1–2 constraints still hold (core Tauri-free and without networking/SQLite; every action is a registry command; MCP tools generated, never hand-written; no TODO/mock in done code; UI strings in en/ru/zh-CN; docs bilingual `X.md` + `X.ru.md`; English comments; Conventional Commits; whole suite green before every commit).
- No KiCad library file (symbols, footprints, 3D models, `LICENSE.md`) is committed or bundled. Test fixtures are hand-written by us.
- Official version constant `KICAD_LIBRARY_VERSION = "10.0.8"`. Host `https://gitlab.com`, overridable by env `IDRAFT_KICAD_LIBRARY_URL` (host only, no path). URLs:
  - archive `{host}/kicad/libraries/{repo}/-/archive/{v}/{repo}-{v}.tar.gz` for `kicad-symbols`, `kicad-footprints`;
  - model `{host}/kicad/libraries/kicad-packages3D/-/raw/{v}/{path}`;
  - tags `{host}/api/v4/projects/kicad%2Flibraries%2Fkicad-symbols/repository/tags?per_page=100`.
- Supported formats: `.kicad_sym` (one or many symbols), `.kicad_symdir/*.kicad_sym`, `.pretty/*.kicad_mod`; file `version` ≥ 20211014 (KiCad 6). Newer than the newest known version → read anyway, one warning.
- Item ids: `<Library>:<Name>` (e.g. `Device:R`, `Resistor_SMD:R_0603_1608Metric`). Library name = file/dir name without extension; a name already taken by another source gets ` (<source label>)` appended.
- Budgets (official 10.0.8 on the CI runner, release build): full index ≤ 60 s; search p95 ≤ 50 ms; database ≤ 200 MB.
- `library_search`: `limit` default 20, max 200; `offset` default 0.
- Database file `<app_data_dir>/library.sqlite`; 3D model cache `<app_data_dir>/models/`. `app_data_dir()` from `idraft_mcp_server` as in stage 2.
- Preview geometry is in millimetres, **y axis down** (SVG convention); symbol coordinates (y up in KiCad) are flipped when building the view.
- New `ErrorCode`s: `no_libraries`, `network`, `library_unavailable` — translated in en/ru/zh-CN.
- Local builds: `CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_INCREMENTAL=0`.

## Review Focus

1. Search text with FTS syntax or junk (`"`, `*`, `-`, `AND`, `(`, only spaces, 500 characters) → never an SQLite error; sane results or an empty list.
2. A source folder deleted or renamed on disk → refresh marks the source `missing`, its items stay searchable until the person removes it; nothing crashes.
3. IDraft killed in the middle of indexing → next start shows the previous complete index for that source (ingest is one SQLite transaction) and re-runs the refresh.
4. Network drops or a 404 in the middle of the official download → job `failed` with a readable message (`network`), the previous official index untouched, temporary archive removed.
5. Non-ASCII everywhere: folder `C:\Users\Иван\Мои библиотеки` / `/home/иван/библиотеки`, symbol descriptions in Chinese, escaped quotes and newlines in strings → imported and searchable.

---

### Task 1: `idraft-kicad` — S-expression reader

**Files:**
- Create: `crates/idraft-kicad/Cargo.toml`, `src/lib.rs`, `src/sexpr.rs`, `tests/sexpr.rs`

**Interfaces:**
- Produces: `pub enum Sexpr { List(Vec<Sexpr>, Pos), Atom(String, Pos), Str(String, Pos) }`; `pub struct Pos { pub line: u32, pub col: u32 }`; `pub fn parse(text: &str) -> Result<Sexpr, ParseError>` (exactly one top-level list); `ParseError { pos: Pos, message: String }` implementing `Display` as `line L, column C: message`; helpers on `Sexpr`: `head() -> Option<&str>`, `items() -> &[Sexpr]`, `find(head) -> Option<&Sexpr>`, `find_all(head) -> impl Iterator`, `str_at(i) -> Option<&str>` (Atom or Str), `f64_at(i) -> Option<f64>`.

- [ ] **Step 1: Write failing tests** `parses_nested_lists_atoms_and_strings`, `string_escapes` (`"a \"b\" \\ c\nd"` → `a "b" \ c` newline `d`), `non_ascii_strings` (`"电阻 Резистор"`), `numbers_read_as_f64` (`-1.27`, `1e-3`, `0`), `error_reports_line_and_column` (unclosed list at line 3 → `line 3`), `rejects_trailing_garbage`, `empty_input_is_an_error`.
- [ ] **Step 2: Run** `cargo test -p idraft-kicad --test sexpr` → FAIL (crate missing).
- [ ] **Step 3: Implement** a hand-written byte scanner (no regex, no allocation per token beyond the token's `String`); add the crate to the workspace (it is matched by `crates/*`), deps: `serde`, `schemars`, `thiserror` from the workspace.
- [ ] **Step 4: Run** the tests → PASS; `cargo clippy -p idraft-kicad --all-targets -- -D warnings` clean.
- [ ] **Step 5: Commit** `feat(kicad): S-expression reader with positions`.

### Task 2: `idraft-kicad` — symbols

**Files:**
- Create: `src/symbol.rs`, `tests/symbol.rs`, `tests/fixtures/symbols/` (hand-written: `Basic.kicad_sym` with 3 symbols incl. one `extends`; `Basic.kicad_symdir/Op.kicad_sym` with 2 units + De Morgan style; `v6.kicad_sym` with version 20211014; `future.kicad_sym` with version 20991231 and an unknown node)

**Interfaces:**
- Consumes: `sexpr::parse`, `Sexpr` helpers.
- Produces (all `Serialize + Deserialize + JsonSchema + Clone + Debug + PartialEq`):
  - `Symbol { name, extends: Option<String>, properties: Vec<Property>, pin_names_hidden: bool, pin_numbers_hidden: bool, pin_name_offset: f64, in_bom: bool, on_board: bool, power: bool, units: Vec<SymbolUnit> }`; `Symbol::property(&self, key) -> Option<&str>`; `Symbol::unit_count()`; `Symbol::pins() -> impl Iterator<Item=&Pin>`.
  - `Property { key, value, at: Option<[f64;3]>, hidden: bool }`.
  - `SymbolUnit { unit: u32, body_style: u32, graphics: Vec<Graphic>, pins: Vec<Pin> }` (`unit` 0 = shared by all units).
  - `Graphic` (tag `type`): `Rectangle{start,end,stroke,fill}`, `Circle{center,radius,stroke,fill}`, `Arc{start,mid,end,stroke,fill}`, `Polyline{points,stroke,fill}`, `Bezier{points,stroke,fill}`, `Text{text,at,size,hidden}`, `TextBox{text,start,end,size}`; `stroke: f64` (width), `fill: Fill` (`None|Outline|Background|Color`).
  - `Pin { electrical: String, shape: String, at: [f64;3], length: f64, name: String, number: String, hidden: bool }`.
  - `pub struct SymbolFile { pub version: u32, pub symbols: Vec<Symbol>, pub warnings: Vec<String> }`; `pub fn parse_symbol_file(text: &str) -> Result<SymbolFile, ParseError>`; `pub fn resolve_extends(symbols: &mut [Symbol]) -> Vec<String>` (copies parent `units`, pin flags into children; child properties win; returns names whose parent is missing); `pub const NEWEST_KNOWN_SYMBOL_VERSION: u32 = 20251024`.

- [ ] **Step 1: Failing tests** `reads_properties_units_graphics_and_pins` (from `Basic.kicad_sym`: `Device`-like `R` has `Value`, `ki_keywords`, `ki_fp_filters`, one rectangle, two pins `1`/`2` passive length 1.27), `unit_and_body_style_from_subsymbol_name` (`Op_2_1` → unit 2 style 1), `extends_takes_graphics_and_pins_from_parent`, `missing_parent_is_reported`, `kicad6_file_reads`, `newer_version_reads_with_one_warning`, `unknown_nodes_are_skipped`, `hide_flag_both_syntaxes` (`(hide yes)` and bare `hide`).
- [ ] **Step 2: Run** `cargo test -p idraft-kicad --test symbol` → FAIL.
- [ ] **Step 3: Implement** `symbol.rs`.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(kicad): read KiCad 6–10 symbol libraries`.

### Task 3: `idraft-kicad` — footprints

**Files:**
- Create: `src/footprint.rs`, `tests/footprint.rs`, `tests/fixtures/footprints/Test.pretty/` (hand-written: `R_0603_1608Metric.kicad_mod` with 2 roundrect SMD pads + model; `PinHeader_1x02.kicad_mod` thru-hole circle+rect pads with drill; `Custom.kicad_mod` with a `custom` pad with primitives, `fp_poly`, `fp_arc`, `fp_text_box`; `Old6.kicad_mod` with `version 20211014`)

**Interfaces:**
- Produces: `Footprint { name, description, tags, attributes: Vec<String>, properties: Vec<Property>, pads: Vec<Pad>, graphics: Vec<FpGraphic>, models: Vec<Model3d> }`; `Pad { number, kind: PadKind (Smd|ThruHole|NpThruHole|Connect), shape: PadShape (Rect|RoundRect{ratio}|Circle|Oval|Trapezoid|Chamfered|Custom{primitives: Vec<FpGraphic>}), at: [f64;3], size: [f64;2], drill: Option<Drill{diameter, oval: Option<[f64;2]>}>, layers: Vec<String> }`; `FpGraphic { layer: String, shape: Graphic }` (re-uses `Graphic`); `Model3d { path: String, offset: [f64;3], scale: [f64;3], rotate: [f64;3], hidden: bool }`; `pub fn parse_footprint_file(text: &str) -> Result<FootprintFile{version, footprint, warnings}, ParseError>`; `pub const NEWEST_KNOWN_FOOTPRINT_VERSION: u32 = 20260206`.

- [ ] **Step 1: Failing tests** `smd_resistor_pads_and_model` (2 pads, `RoundRect{ratio:0.25}`, layers `F.Cu F.Paste F.Mask`, model path `${KICAD10_3DMODEL_DIR}/Resistor_SMD.3dshapes/R_0603_1608Metric.step`), `thru_hole_drill`, `custom_pad_primitives`, `graphics_keep_their_layer` (`fp_line` on `F.SilkS`, `fp_rect` on `F.CrtYd`), `description_and_tags`, `kicad6_footprint_reads`.
- [ ] **Step 2: Run** `cargo test -p idraft-kicad --test footprint` → FAIL.
- [ ] **Step 3: Implement** `footprint.rs`.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(kicad): read KiCad 6–10 footprints`.

### Task 4: `idraft-kicad` — preview geometry

**Files:**
- Create: `src/view.rs`, `tests/view.rs`

**Interfaces:**
- Produces: `View { bbox: [f64;4] /* min_x,min_y,max_x,max_y */, items: Vec<ViewItem> }`; `ViewItem` (tag `type`): `Line{a,b,width,role}`, `Rect{a,b,width,fill,role}`, `Circle{center,radius,width,fill,role}`, `Arc{start,mid,end,width,role}`, `Poly{points,width,fill,role}`, `Text{at,text,size,angle,role}`, `Pin{a,b,number,name,role}`, `Pad{at,size,angle,shape: String,number,drill: Option<f64>,role}`; `role: String` = `"body"`/`"pin"`/`"text"` for symbols, the KiCad layer name for footprints (`"F.Cu"`, `"F.SilkS"`…). `pub fn symbol_view(sym: &Symbol, unit: u32, body_style: u32) -> View` (includes unit-0 items; pin line from `at` along its angle by `length`; texts for visible `Reference`/`Value` only; y flipped); `pub fn footprint_view(fp: &Footprint) -> View` (bezier → poly; text `${REFERENCE}` → `REF**`).

- [ ] **Step 1: Failing tests** `symbol_y_axis_is_flipped` (pin at `(0 3.81 270)` length 1.27 → line from y=-3.81 to y=-2.54), `unit_view_includes_shared_unit`, `bbox_covers_all_items`, `footprint_pads_and_layers`, `hidden_properties_not_drawn`, `bbox_of_empty_view_is_zero`.
- [ ] **Step 2: Run** `cargo test -p idraft-kicad --test view` → FAIL.
- [ ] **Step 3: Implement** `view.rs`.
- [ ] **Step 4: Run** the whole crate → PASS.
- [ ] **Step 5: Commit** `feat(kicad): preview geometry for symbols and footprints`.

### Task 5: `idraft-library` — query and parameter parsing

**Files:**
- Create: `crates/idraft-library/Cargo.toml`, `src/lib.rs`, `src/query.rs`, `src/params.rs`, `tests/query.rs`

**Interfaces:**
- Produces: `pub struct Quantity { pub value: f64, pub unit: Option<Unit> }`; `pub enum Unit { Ohm, Farad, Henry, Volt, Ampere, Watt, Hertz }`; `pub fn parse_quantity(token: &str) -> Option<Quantity>`; `pub fn format_value(q: &Quantity) -> String` (KiCad style, no unit for Ω/F/H: `10k`, `100n`, `4.7u`, `2.2u`; with unit otherwise: `3.3V`); `pub enum Category { Resistor, Capacitor, Inductor, Led, Diode, Button, Connector, Regulator, Crystal, Fuse, Transistor }`; `pub fn category_word(token: &str) -> Option<Category>`; `pub fn package_of(name: &str) -> Option<String>` (normalized: chips → imperial `0603`, metric alias kept separately via `pub fn chip_metric(imperial) -> Option<&str>`; families `SOT-23`, `SOT-23-5`, `SOT-223`, `SOD-123`, `SOIC-8`, `TSSOP-20`, `QFN-32`, `DFN-8`, `LQFP-48`, `TO-220`, `DIP-8`, `BGA-…`); `pub struct ParsedQuery { pub text: Vec<String>, pub category: Option<Category>, pub value: Option<Quantity>, pub package: Option<String> }`; `pub fn parse_query(q: &str) -> ParsedQuery`; `pub fn params_from_text(name: &str, description: &str) -> Vec<(Unit, f64)>` (voltages/currents in names and descriptions).
- Rules (spec §8): prefixes `p n u µ мк m k к M М G`; `4k7` = 4.7k, `3V3` = 3.3 V; decimal comma; unit words `Ω ohm Ом F Ф H Гн V В A А W Вт Hz Гц`. A bare value with `k`/`M` and no category ⇒ resistor; bare `p`/`n`/`u` ⇒ capacitor; a unit decides the category (F→capacitor, H→inductor, Ω→resistor).
- Category vocabulary (en/ru/zh, lower-case, incl. plural/declined forms): resistor резистор резисторы 电阻; capacitor cap конденсатор конденсаторы 电容; inductor дроссель индуктивность катушка 电感; led светодиод светодиоды 发光二极管; diode диод 二极管; button switch кнопка кнопки 按钮 按键; connector разъём разъем 连接器; regulator ldo стабилизатор 稳压器; crystal кварц 晶振; fuse предохранитель 保险丝; transistor mosfet транзистор 晶体管.

- [ ] **Step 1: Failing tests** — table test `quantities` (`10k`→10000 None; `10к`; `4k7`→4700; `100n`→1e-7; `100nF`→Farad; `0,1мкФ`→1e-7 Farad; `0.1u`; `3V3`→3.3 Volt; `3.3V`; `600mA`→0.6 Ampere; `2.2uH`→Henry; `abc`→None); `format_value_kicad_style`; `category_words_three_languages`; `packages` (`R_0603_1608Metric`→`0603`, `LED_0603_1608Metric`→`0603`, `SOT-23-5`, `SOT-23-5_HandSoldering`→`SOT-23-5`, `SOIC-8_3.9x4.9mm_P1.27mm`→`SOIC-8`, `TO-220-3_Vertical`→`TO-220`, `1608`→`0603`); `query_resistor_10k_0603` (`резистор 10к 0603` → Resistor, 10000, `0603`, text empty); `query_bare_values_pick_category`; `query_keeps_free_text` (`ESP32-C3 module` → text `["esp32-c3","module"]`); `params_from_description` (`"…3.3V fixed positive output, SOT-23-5"`, `"600mA …"`).
- [ ] **Step 2: Run** `cargo test -p idraft-library --test query` → FAIL.
- [ ] **Step 3: Implement** (crate deps now: `idraft-kicad` path, workspace `serde`, `serde_json`, `schemars`, `thiserror`).
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(library): parse search queries, values and packages`.

### Task 6: Core — library command kinds, `LibraryApi`, ten commands

**Files:**
- Create: `crates/idraft-core/src/library.rs`, `src/commands/library.rs`, `tests/library_commands.rs`
- Modify: `crates/idraft-core/Cargo.toml` (+ `idraft-kicad`), `src/lib.rs`, `src/registry.rs` (`CommandKind::Library`, `CommandKind::LibraryQuery`, serialized `library`, `library_query`), `src/engine.rs`, `src/error.rs`, `src/commands/mod.rs`; `crates/idraft-mcp-server/src/tools.rs` (+ its tests); `apps/desktop/src/lib/ipc.ts` (`CommandKind` type); `apps/desktop/src/features/palette/CommandPalette.tsx` (show results for `library_query` like `query`); locales (`commands.library_*` title/description and `errors.no_libraries|network|library_unavailable` in en/ru/zh-CN)

**Interfaces:**
- Produces in `idraft_core::library` (all serde + JsonSchema): `SourceId(u64)`, `JobId(u64)`; `SourceKind { Official, KicadInstall, Folder }`; `SourceState { Ready, Indexing, Missing, Failed }`; `SourceInfo { id, kind, label, path: Option<String>, version: Option<String>, symbols: u64, footprints: u64, state, update_available: Option<String>, license: Option<String> }`; `JobKind { InstallOfficial, AddFolder, Refresh, FetchModel }`; `JobState { Queued, Running, Done, Failed }`; `SkippedFile { path, error }`; `JobStatus { id, kind, state, progress: f32, message: Option<String>, symbols: u64, footprints: u64, skipped: Vec<SkippedFile>, error: Option<String> }`; `LibraryOverview { sources: Vec<SourceInfo>, jobs: Vec<JobStatus>, detected_kicad: Vec<String> }`; `ItemKind { Part, Symbol, Footprint }`; `SearchRequest { query: String, kind: Option<ItemKind>, library: Option<String>, package: Option<String>, limit: Option<u32>, offset: Option<u32> }`; `SearchHit { kind, symbol_id: Option<String>, footprint_id: Option<String>, value: Option<String>, title: String, description: String, library: String, package: Option<String>, params: Vec<String> }`; `SearchResponse { hits: Vec<SearchHit>, total: u64, query: ParsedQueryInfo{category: Option<String>, value: Option<String>, package: Option<String>, text: Vec<String>} }`; `SymbolDetails { id, library, symbol: idraft_kicad::Symbol, views: Vec<UnitView{unit, body_style, view: idraft_kicad::View}> }`; `ModelState { NoModel, Available{path}, Downloadable, NotInLibrary }`; `FootprintDetails { id, library, footprint: idraft_kicad::Footprint, view: View, model: ModelState }`; `ModelFetch { path: Option<String>, job_id: Option<JobId> }`.
- `pub trait LibraryApi: Send + Sync` with `list`, `install_official(Option<String>) -> JobId`, `add_folder(PathBuf) -> JobId`, `refresh(Option<SourceId>) -> JobId`, `remove(SourceId)`, `job(JobId) -> JobStatus`, `search(&SearchRequest) -> SearchResponse`, `symbol(&str) -> SymbolDetails`, `footprint(&str) -> FootprintDetails`, `fetch_model(&str) -> ModelFetch` — every method returns `Result<_, CoreError>`.
- `Engine::with_library(lib: Arc<dyn LibraryApi>) -> Engine`; `Ctx::library(&self) -> Result<&dyn LibraryApi, CoreError>` (`library_unavailable` when none). Library kinds skip the "no project" check and the "busy" check (they never touch the document) and record nothing in history.
- Commands (kind): `library_list` (LibraryQuery), `library_install_official{version?}` (Library), `library_add_folder{path}` (Library; relative path → `invalid_params`), `library_refresh{source_id?}` (Library), `library_remove{source_id}` (Library), `library_job{job_id}` (LibraryQuery), `library_search{…SearchRequest}` (LibraryQuery; `limit` > 200 → `invalid_params`), `library_get_symbol{id}` (LibraryQuery), `library_get_footprint{id}` (LibraryQuery), `library_fetch_model{footprint_id}` (Library). Descriptions in English written for agents (say what ids look like and that `library_search` returns parts = symbol + footprint + value).
- MCP annotations: `LibraryQuery` → read-only; `library_remove` → idempotent, not destructive; other `Library` → not read-only, not destructive; all `open_world(false)` except `library_install_official` and `library_fetch_model` (`open_world(true)`, they reach GitLab).

- [ ] **Step 1: Failing tests** in `tests/library_commands.rs` with a test-only `LibraryApi` implementation that records calls: `library_commands_work_without_a_project`, `library_commands_run_while_an_agent_transaction_is_open`, `library_commands_leave_history_alone`, `without_library_service_commands_say_library_unavailable`, `relative_folder_is_invalid_params`, `search_limit_over_200_is_invalid_params`, `kinds_are_library_and_library_query`; in `idraft-mcp-server/tests/tools.rs`: `library_tool_annotations`. The existing parity and translation-completeness tests must fail until locales have the new keys.
- [ ] **Step 2: Run** `cargo test -p idraft-core --test library_commands` and `pnpm -C apps/desktop test` → FAIL.
- [ ] **Step 3: Implement** core types, trait, engine changes, commands, annotations, palette result view for `library_query`, `CommandKind` TS type, locale keys.
- [ ] **Step 4: Run** `bash test-all.sh` (cargo + vitest) → PASS.
- [ ] **Step 5: Commit** `feat(core): library commands behind a LibraryApi service`.

### Task 7: `idraft-library` — index, sources, folders

**Files:**
- Create: `src/db.rs` (schema + migrations), `src/ingest.rs` (scan + parse + write), `src/library.rs` (`Library`), `tests/index.rs`, `tests/fixtures/` (re-use `idraft-kicad` fixtures by path `../idraft-kicad/tests/fixtures`)
- Modify: `Cargo.toml` (+ `rusqlite` with `bundled`, `flate2`, `idraft-core`)

**Interfaces:**
- Consumes: parsers (Tasks 2–4), `package_of`, `params_from_text` (Task 5), core DTOs (Task 6).
- Produces: `pub struct Library` (cheap `Clone`, `Arc` inside); `Library::open(data_dir: &Path) -> Library` (never fails: a database that does not open or has an unknown `user_version` is renamed `library.sqlite.broken` and recreated; sources are then re-indexed by the startup refresh); `Library::add_source(&self, kind: SourceKind, path: &Path, label: &str) -> Result<SourceId, CoreError>`; `Library::remove_source(&self, id: SourceId) -> Result<(), CoreError>`; `Library::ingest_folder(&self, source: SourceId, progress: &dyn Fn(f32)) -> Result<JobStatus, CoreError>` and `Library::refresh_source(&self, source: SourceId, progress: &dyn Fn(f32)) -> Result<JobStatus, CoreError>` (blocking; used by the jobs of Task 9 and by tests).
- Schema (pin these names; `PRAGMA user_version = 1`): `sources(id, kind, label, path, version, state, license, indexed_at)`; `files(source_id, path, size, mtime)`; `symbols(id PRIMARY KEY, source_id, library, name, description, keywords, fp_filters, footprint, datasheet, pins, units, power, package, data BLOB)`; `footprints(id PRIMARY KEY, source_id, library, name, description, tags, pads, smd, package, model, data BLOB)`; `params(item_id, unit, value)`; `items_fts` = FTS5 `(id UNINDEXED, kind UNINDEXED, name, library, description, keywords, tokenize="unicode61 separators '_-.'", prefix='2 3')`; `meta(key PRIMARY KEY, value)`. `data` = zlib-compressed JSON of the resolved `Symbol` / `Footprint`.
- Rules: one SQLite transaction per source ingest (delete old rows → insert → commit); `extends` resolved per library before insert; a file that fails to parse goes to `skipped` and the rest continues; folder scan finds `*.kicad_sym`, `*.kicad_symdir`, `*.pretty`; refresh skips a source whose file list fingerprint (paths, sizes, mtimes) is unchanged; a source path that no longer exists → state `missing`, rows kept.

- [ ] **Step 1: Failing tests** `add_folder_indexes_symbols_and_footprints` (counts from fixtures), `symdir_and_single_file_both_indexed`, `ids_are_library_colon_name`, `same_library_name_in_two_sources_gets_suffix`, `unchanged_folder_is_not_reindexed`, `changed_file_is_reindexed`, `remove_source_drops_its_items`, `bad_file_is_skipped_with_reason`, `broken_database_is_recreated`, and Review Focus: `deleted_folder_marks_source_missing_and_keeps_items` (RF2), `interrupted_ingest_keeps_previous_index` (RF3: a progress callback that panics mid-ingest, then reopen → old counts), `non_ascii_paths_and_text` (RF5: temp dir `библиотеки 电子`, a symbol with Chinese description and escaped quotes).
- [ ] **Step 2: Run** `cargo test -p idraft-library --test index` → FAIL.
- [ ] **Step 3: Implement** `db.rs`, `ingest.rs`, `Library::open`, `ingest_folder`, `get_symbol`/`get_footprint` helpers (decompress + `view::*`).
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(library): SQLite index of KiCad folders`.

### Task 8: `idraft-library` — search and parts

**Files:**
- Create: `src/search.rs`, `tests/search.rs`, `tests/fixtures/search/` (hand-written mini library: `Device.kicad_symdir` with `R`, `R_Small`, `C`, `L`, `LED`, `D`; `Switch.kicad_symdir/SW_Push`; `Regulator_Linear.kicad_symdir/{AMS1117-3.3,AP2112K-3.3,LM7805_TO220}`; `RF_Module.kicad_symdir/ESP32-C3-WROOM-02`; `Connector.kicad_symdir/USB_C_Receptacle`; footprints `Resistor_SMD.pretty/{R_0402_1005Metric,R_0603_1608Metric,R_0805_2012Metric}`, `Capacitor_SMD.pretty/C_0603_1608Metric`, `LED_SMD.pretty/LED_0603_1608Metric`, `Package_TO_SOT_SMD.pretty/SOT-223-3_TabPin2`)

**Interfaces:**
- Consumes: Task 5 parsing, Task 7 schema.
- Produces: `Library::search(&SearchRequest) -> Result<SearchResponse, CoreError>` (the `LibraryApi::search` body).
- Algorithm (in this order):
  1. `parse_query`; build an FTS5 query **only from quoted tokens** (`"tok"*` per text token, joined by AND) — user text is never pasted into FTS syntax raw.
  2. If a category is present: candidate symbols = preferred generic symbols (`Device:R`, `Device:C`, `Device:L`, `Device:LED`, `Device:D`, `Switch:SW_Push`, `Device:Crystal`, `Device:Fuse`) first, then FTS hits whose keywords contain the category word; with a package: footprints matching any glob in the symbol's `ki_fp_filters` and `package` → `Part` hits (`value` = `format_value` when a value was given).
  3. Text hits: rank exact name (case-insensitive) > name prefix > bm25; a value/voltage in the query boosts items whose `params` match within 1 %.
  4. Filters `kind`, `library`, `package`; then `offset`/`limit`; `total` before paging.
  5. No sources at all → `Err(no_libraries)` with message "no libraries yet: call library_install_official or library_add_folder".

- [ ] **Step 1: Failing tests** `resistor_10k_0603_gives_part` (first hit: Part `Device:R` + `Resistor_SMD:R_0603_1608Metric`, value `10k`), `led_0603_in_russian`, `ldo_3v3_finds_regulators` (`LDO 3.3V` → both `AMS1117-3.3` and `AP2112K-3.3` in top 5, `LM7805_TO220` after them), `esp32_c3`, `usb_c`, `button_russian` (`кнопка` → `Switch:SW_Push` first), `exact_name_first` (`R` → `Device:R` first), `filters_kind_library_package`, `paging_and_total`, `empty_index_says_no_libraries`, RF1 `fts_syntax_is_harmless` (queries `"`, `*`, `-`, `AND`, `(`, `   `, 500×`a` → Ok, no panic).
- [ ] **Step 2: Run** `cargo test -p idraft-library --test search` → FAIL.
- [ ] **Step 3: Implement** `search.rs`.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(library): text and parametric search with parts`.

### Task 9: `idraft-library` — jobs, official download, installed KiCad, 3D models

**Files:**
- Create: `src/jobs.rs`, `src/official.rs`, `src/models.rs`, `src/detect.rs`, `src/api.rs` (`impl LibraryApi for Library`), `tests/jobs.rs`, `tests/official.rs`, `tests/models.rs`
- Modify: `Cargo.toml` (+ `tar`, `reqwest` blocking/rustls-tls-native-roots, dev: `tempfile`, `tiny_http` or a std `TcpListener` server in the test)

**Interfaces:**
- Produces: jobs run one at a time on a dedicated worker thread (FIFO queue); `Library::wait(job: JobId, timeout: Duration) -> JobStatus` for tests and headless; `official::archive_url(host, repo, version)`, `official::model_url(host, version, path)`; `Library::ingest_archives(&self, symbols_tgz: &Path, footprints_tgz: &Path, version: &str, progress) -> Result<JobStatus, CoreError>` — reads `.tar.gz` as a stream without unpacking (strip the top `kicad-symbols-<v>/` dir; keep `LICENSE.md` text in `sources.license`); install job = download both archives into `<data>/tmp/`, `ingest_archives`, delete the archives (also on failure); a new official version replaces the old official source only after its ingest committed.
- Update check: at most once per 24 h (`meta.last_tag_check`), newest tag matching `^10\.0\.\d+$` greater than the installed version → `SourceInfo.update_available`. Failures are silent.
- `detect::kicad_installs() -> Vec<PathBuf>`: Linux `/usr/share/kicad`, `/usr/local/share/kicad`, `/var/lib/flatpak/app/org.kicad.KiCad/current/active/files/share/kicad`; Windows `%ProgramFiles%\KiCad\*\share\kicad`; keep those that contain `symbols` or `footprints`.
- 3D models (`models.rs`): resolve `${KICAD6..10_3DMODEL_DIR}` / `${KISYS3DMOD}`: official source → `model_url` (prefer `.step`: replace `.wrl`); folder/KiCad-install source → `<source>/3dmodels/<rel>` or `<source>/<lib>.3dshapes/<file>` if it exists → `Available`; cache path `<data>/models/<version>/<rel path>`; `fetch_model` returns `{path}` if cached/local, else queues a `FetchModel` job.
- `add_folder` with a path returned by `detect::kicad_installs()` creates a `KicadInstall` source labelled `KiCad (<path>)`; any other path a `Folder` source labelled with the folder name.
- Errors: HTTP failure/timeout → `ErrorCode::Network` with the host and status in the message.
- Plan ruling vs spec §11: the card shows «Скачать 3D-модель» without the size (the size needs one network request per card); the size is shown once downloaded — cost: low.

- [ ] **Step 1: Failing tests** with a local HTTP server serving tar.gz built in the test from fixtures: `install_official_from_local_server` (counts, `license` stored, archives deleted), `jobs_run_one_after_another`, `new_official_version_replaces_old_after_success`, RF4 `failed_download_keeps_previous_index` (server returns 404 for footprints → job `Failed`, error code text mentions `404`, old counts intact, no file left in `<data>/tmp`), `update_available_from_tags`, `model_cached_after_fetch`, `model_prefers_step`, `folder_model_is_available_locally`, `detect_finds_share_kicad_dirs` (fake root via a `pub fn kicad_installs_in(roots: &[PathBuf])`).
- [ ] **Step 2: Run** `cargo test -p idraft-library --test jobs --test official --test models` → FAIL.
- [ ] **Step 3: Implement**; also `impl LibraryApi for Library` wiring every trait method.
- [ ] **Step 4: Run** `cargo test -p idraft-library` → PASS.
- [ ] **Step 5: Commit** `feat(library): download official KiCad libraries and 3D models in background jobs`.

### Task 10: Wire libraries into the app, headless and MCP

**Files:**
- Modify: `apps/desktop/src-tauri/Cargo.toml` (+ `idraft-library`), `src/lib.rs`, `src/headless.rs`, `src/selftest.rs` (self test opens a `Library` in a temp dir and runs `library_list`); `crates/idraft-mcp-server` resource text `idraft://docs/getting-started-for-agents` (+ section «Finding parts»); `docs/agents/getting-started*.md` if that resource is generated from it
- Test: `apps/desktop/src-tauri/tests/mcp_runtime.rs` (+ `agent_searches_library_over_mcp`), `crates/idraft-mcp-server/tests/http.rs` or existing MCP client test file

**Interfaces:**
- Consumes: `Library::open(&app_data_dir())`, `Engine::with_library(Arc::new(library))`; at startup queue `library_refresh` (all sources) — a few seconds of background work is acceptable (owner).

- [ ] **Step 1: Failing test** `agent_searches_library_over_mcp`: a real rmcp client against the HTTP server with a `Library` pointing at the Task 8 fixtures → `library_search {"query":"резистор 10к 0603"}` first hit `Device:R` + `R_0603_1608Metric`, then `library_get_symbol {"id":"Device:R"}` returns `views[0].view.items` non-empty; `tools/list` contains all ten `library_*` tools.
- [ ] **Step 2: Run** `cargo test -p idraft-desktop --test mcp_runtime agent_searches_library` → FAIL.
- [ ] **Step 3: Implement** the wiring in window and headless; getting-started section.
- [ ] **Step 4: Run** full `test-all.sh` + `idraft --selftest` on a debug build → PASS.
- [ ] **Step 5: Commit** `feat(desktop): libraries in the window, headless mode and MCP`.

### Task 11: UI — Libraries view, preview, settings

**Files:**
- Create: `apps/desktop/src/stores/library.ts` (+ `.test.ts`), `src/features/library/{SideRail,LibraryView,ResultList,ItemCard,Preview,EmptyLibraries,JobProgress}.tsx` (+ tests), `src/features/settings/LibrariesSection.tsx` (+ test)
- Modify: `src/app/App.tsx` (side rail with views `project`/`library`; library view available without a project), `src/components/StatusBar` usage (job progress), `src/lib/ipc.ts` (TS types mirroring Task 6 DTOs), `src/features/settings/SettingsDialog.tsx`, locales ×3

**Interfaces:**
- Consumes: commands via `executeCommand('library_*', …)`.
- Produces: `libraryStore` (Zustand): `overview`, `query`, `filters`, `results`, `selected`, `details`; `search(q)` debounced 150 ms; `pollJobs()` every 400 ms while any job is `queued|running`, then refreshes `overview` and re-runs the current search.
- Behaviour: result list renders only visible rows (fixed row height 44 px, windowing by scroll offset — no new dependency); card shows symbol (unit/body-style switcher when > 1) and footprint `Preview` side by side, properties, pins table (number, name, type), datasheet link (`http(s)` only, via `ExternalLink`), model state button («Скачать 3D-модель» → `library_fetch_model`); `Preview` draws `View` as SVG, `viewBox` from `bbox` with 10 % margin, colours from CSS theme variables (copper, silk, fab, courtyard, body, pin); empty state (spec §11) with the license line and link `https://gitlab.com/kicad/libraries/kicad-symbols/-/blob/10.0.8/LICENSE.md`; Settings → Libraries: sources list (label, version, counts, state, update available), Refresh / Remove / Add folder (Tauri dialog `open({directory:true})`), license text in a collapsible block.

- [ ] **Step 1: Failing tests** `store_searches_and_pages`, `store_polls_jobs_until_done`, `result_list_renders_only_visible_rows` (5 000 hits → < 60 rows in DOM), `card_shows_previews_and_pins`, `datasheet_tilde_shows_no_link`, `preview_viewbox_from_bbox`, `empty_state_offers_download_install_and_folder` (detected KiCad shown only when detected), `settings_lists_sources_and_removes`; translation completeness already covers new keys.
- [ ] **Step 2: Run** `pnpm -C apps/desktop test` → FAIL.
- [ ] **Step 3: Implement** with the `frontend-design` skill's guidance, matching the existing look (IBM Plex, `pcb-grid`, theme tokens).
- [ ] **Step 4: Run** `pnpm lint && pnpm -C apps/desktop test` → PASS.
- [ ] **Step 5: Commit** `feat(ui): libraries view with search, previews and settings`.

### Task 12: Acceptance on the real KiCad 10.0.8 libraries + CI

**Files:**
- Create: `crates/idraft-library/tests/kicad_official.rs` (`#[ignore]`, needs `IDRAFT_KICAD_ARCHIVES=<dir with kicad-symbols-10.0.8.tar.gz and kicad-footprints-10.0.8.tar.gz>`)
- Modify: `.github/workflows/ci.yml` (Linux job: cache `~/.cache/idraft-kicad/10.0.8` keyed `kicad-libs-10.0.8`; download with curl on cache miss; run `cargo test --release -p idraft-library --test kicad_official -- --ignored --nocapture`)

- [ ] **Step 1: Write the test**: `ingest_archives` → `symbols == 22911`, `footprints == 15468`, `skipped` empty (print any skipped with reasons); every symbol's `views` and every footprint's `view` build without panic; queries (top 5): `USB-C receptacle` → an id starting `Connector:USB_C_Receptacle`; `LDO 3.3V` → contains `Regulator_Linear:AMS1117-3.3` or `Regulator_Linear:AP2112K-3.3`; `ESP32-C3` → `RF_Module:ESP32-C3-WROOM-02`; `светодиод 0603` → Part `Device:LED` + `LED_SMD:LED_0603_1608Metric`; `кнопка` → `Switch:SW_Push`; `резистор 10к 0603` → Part `Device:R` + `Resistor_SMD:R_0603_1608Metric` value `10k`; timing: ingest ≤ 60 s, 200 mixed queries p95 ≤ 50 ms; `library.sqlite` ≤ 200 MB. Print the timings and size. Plan ruling vs spec §13: the content is pinned by the exact counts; the archives' sha256 is printed, not enforced, because GitLab builds archives on the fly and their bytes may change — cost: a silently changed archive with the same counts would pass.
- [ ] **Step 2: Run** locally with the archives in the scratchpad → expect failures to drive fixes in Tasks 2–8 code (record each as a ledger ruling or fix with a regression test added to the owning crate's fixture tests).
- [ ] **Step 3: Fix** until green; add the CI step.
- [ ] **Step 4: Run** full suite → PASS; push and confirm the CI step is green.
- [ ] **Step 5: Commit** `test(library): acceptance on the official KiCad 10.0.8 libraries`.

### Task 13: e2e, demo, docs, licenses

**Files:**
- Create: `e2e/specs/library.e2e.ts`, `e2e/support/kicadServer.ts` (serves tar.gz built from the Task 8 fixtures on a free port; spec runs after `agent`)
- Modify: `e2e/wdio.conf.ts` (env `IDRAFT_KICAD_LIBRARY_URL` for the app), `NOTICE` (KiCad libraries attribution + license note; `rusqlite`/SQLite, `flate2`, `tar`, `reqwest`), `STATUS.md`/`.ru.md` (stage 3 section; Next: stage 4), `docs/ARCHITECTURE.md`/`.ru.md` (§10 «Libraries»), `README.md`/`.ru.md` (stage 3 + screenshots), `docs/agents/getting-started*.md`, `docs/screenshots/stage3/`

- [ ] **Step 1: Failing e2e** `installs official libraries and finds a resistor`: open Libraries view → empty state → «Скачать официальные библиотеки KiCad» → progress → search `резистор 10к 0603` → first row `R · 10k · R_0603_1608Metric` → card shows two previews (`svg [data-role]` elements present) and the pins table.
- [ ] **Step 2: Run** `xvfb-run -a pnpm e2e` → FAIL.
- [ ] **Step 3: Implement** server, config; then docs, NOTICE, STATUS, ARCHITECTURE, README.
- [ ] **Step 4: Run** full suite + e2e (3 consecutive green runs) → PASS; take 2× screenshots of the real window with the real KiCad 10.0.8 index: empty state, search results + card (light, en), Russian dark theme, Settings → Libraries.
- [ ] **Step 5: Commit** `docs: stage 3 libraries` and `test(e2e): library install and search`; push; CI green on both OSes.
