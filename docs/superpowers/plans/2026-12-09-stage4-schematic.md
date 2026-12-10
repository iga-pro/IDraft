# IDraft Stage 4 «Schematic + ERC» Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A person or an agent draws a multi-sheet hierarchical schematic from library parts (90° wires, labels, power, buses), checks it with a configurable ERC, numbers parts, sees it identically on screen, in an agent screenshot, in PDF and SVG, and can import a KiCad `.kicad_sch` project.

**Architecture:** The schematic lives in the existing entity store of `Document` (format v2). `idraft-core` gains `schematic/` (model, geometry, connectivity, ERC, annotation, routing, scene building) and the `sch_*`, `erc_*`, `view_*`, `export_*`, `import_*` commands. New pure crate `idraft-render` owns the scene primitive types, the embedded font (glyph outlines) and the PNG/SVG/PDF writers; core depends on it. `idraft-kicad` learns `.kicad_sch`. The desktop UI gets a «Схема» view: a Pixi.js canvas that draws scene chunks fetched with `sch_scene`, editing tools that end in registry commands, a sheet tree, an ERC panel.

**Tech Stack:** Rust 1.97 / edition 2024; `rstar` 0.12, `tiny-skia` 0.11, `ttf-parser` 0.25, `fontdb` 0.23, `pdf-writer` 0.12, `png` (via tiny-skia); React 19, Zustand, `pixi.js` 8.23 (WebGL, Canvas renderer fallback); i18next as before.

**Spec:** `docs/superpowers/specs/2026-12-09-stage4-schematic-design.md` (sections 1–16).

## Global Constraints

- All stage 1–3 constraints still hold (core Tauri-free, without networking/SQLite; every action is a registry command; MCP tools generated, never hand-written; no TODO/mock in done code; UI strings in en/ru/zh-CN; docs bilingual `X.md` + `X.ru.md`; English comments; Conventional Commits; whole suite green before every commit; no KiCad library or project files committed — fixtures hand-written).
- Coordinates in memory: `i64` nanometres; y axis **down**. In the file and in MCP params/results: millimetres as JSON numbers, at most 6 decimals; mm→nm rounds to nearest; round trip exact.
- Default grid 1.27 mm; allowed 0.635 / 1.27 / 2.54 mm.
- `FORMAT_VERSION = 2`; v1 files open and save as v2; newer → `format_too_new`. Save is byte-identical when nothing changed (entities sorted by id, pretty JSON, trailing newline).
- Rotation ∈ {0, 90, 180, 270}; mirror ∈ {none, x, y}.
- Sheet frames: A4 (default), A3, A2, Letter; title block fields: title, revision, date, author, page.
- Net name priority: power > global > hierarchical > local; unnamed net `Net-(<Ref>-Pad<n>)`.
- ERC rule ids (stable, used in files, MCP and i18n): `pin_not_connected`, `no_connect_connected`, `pin_conflict`, `power_pin_not_driven`, `single_pin_net`, `duplicate_reference`, `unannotated`, `label_not_connected`, `global_label_shape_mismatch`, `hierarchical_label_mismatch`, `wire_dangling`, `missing_footprint`. Levels: `error | warning | off`.
- Performance budgets (release build, CI runner): scene build of a 500-symbol / 3000-wire sheet ≤ 200 ms; scene update after one edit ≤ 20 ms; connectivity of that sheet ≤ 20 ms; ERC on 2000 symbols ≤ 1 s; PNG screenshot of the 500-symbol sheet ≤ 2 s; UI update after a command ≤ 50 ms. FPS is measured and reported in CI, never a gate.
- `view_screenshot_2d`: `target` = `schematic`, optional `sheet`, `area` (mm rect), `width`/`height` default 1600×1000, max 4096, `theme` `light|dark`; returned to MCP as image content `image/png`.
- Embedded font: IBM Plex Sans Regular (OFL-1.1) TTF in `crates/idraft-render/fonts/` with its `LICENSE.txt`; CJK falls back to system fonts via `fontdb`; missing glyph → `.notdef` box.
- Keymap presets `blender` (default) and `kicad`.
- Multi-instance sheets: not supported; KiCad import duplicates reused sheets and says so in the report.
- Local builds: `CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_INCREMENTAL=0`.

## Review Focus

1. Deleting a symbol with wires attached, or a whole sheet with content and sheet pins used by the parent → one undo step restores everything exactly; ERC afterwards reports dangling wires instead of crashing.
2. Rotating / mirroring a multi-unit or De Morgan symbol → its pins move with it, and wires that were on the pins stay connected only if they still touch (no silent re-attachment).
3. A `.idraft` file edited by hand (unknown entity type, an instance whose `LibSymbol` is missing, a wire on a missing sheet) → `invalid_file` with what and where; never a panic.
4. An agent edits the sheet while the person drags a part → the drag's single command either applies to the current state or fails with `busy`, and the canvas reloads the affected chunks; no ghost objects.
5. A KiCad project with a missing sub-sheet file, a non-ASCII path (`/home/иван/плата/`), Windows separators in `(property "Sheetfile" "sub\\a.kicad_sch")`, or a sheet used twice → import finishes with a report; nothing crashes.

---

### Task 1: Schematic model and format v2

**Files:**
- Create: `crates/idraft-core/src/schematic/{mod.rs,units.rs,model.rs}`, `crates/idraft-core/tests/schematic_model.rs`
- Modify: `crates/idraft-core/src/model/document.rs` (Entity variants, `FORMAT_VERSION = 2`), `crates/idraft-core/src/io.rs` (v1→v2 migration, validation)

**Interfaces:**
- Produces:
  - `units.rs`: `pub type Nm = i64`; `pub struct Pt { pub x: Nm, pub y: Nm }` serialized as `[mm, mm]`; `pub fn mm(v: f64) -> Nm`; `pub fn to_mm(v: Nm) -> f64`; `pub enum Rot { R0, R90, R180, R270 }` (serialized as 0/90/180/270); `pub enum Mirror { None, X, Y }`; `pub struct Transform { at: Pt, rot: Rot, mirror: Mirror }` with `fn apply(&self, p: Pt) -> Pt` (KiCad order: mirror, then rotate, then translate).
  - `model.rs` (all `Serialize + Deserialize + JsonSchema + Clone + Debug + PartialEq`): `Sheet { name, frame: Frame, title_block: TitleBlock, page: u32, parent: Option<EntityId> }`; `SheetSymbol { sheet: EntityId /*placed on*/, child: EntityId, at: Pt, size: Pt, pins: Vec<SheetPin> }`; `SheetPin { name, shape: LabelShape, at: Pt }`; `LibSymbol { lib_id: String, library: String /*SymbolDetails.library*/, symbol: idraft_kicad::Symbol }`; `SymbolInstance { sheet, lib: EntityId, unit: u32, body_style: u32, transform: Transform, fields: Vec<Field>, in_bom: bool, on_board: bool }`; `Field { key, value, at: Pt, rot: Rot, visible: bool }`; `Wire { sheet, a: Pt, b: Pt }`; `BusWire { sheet, a, b }`; `Junction { sheet, at }`; `NoConnect { sheet, at }`; `BusEntry { sheet, at: Pt, size: Pt }`; `Label { sheet, kind: LabelKind /*local|global|hierarchical*/, text, at, rot, shape: LabelShape /*input|output|bidirectional|tri_state|passive*/ }`; `Text { sheet, text, at, rot, size: Nm }`; `SchematicSettings { grid: Nm, erc: ErcSettings, annotation: AnnotationSettings }` (one per document, created with the first sheet).
  - `Entity` gains variants `Sheet`, `SheetSymbol`, `LibSymbol`, `Symbol(SymbolInstance)`, `Wire`, `Bus`, `Junction`, `NoConnect`, `BusEntry`, `Label`, `Text`, `SchematicSettings`; `Entity::sheet(&self) -> Option<&EntityId>`.
  - `pub fn validate(doc: &Document) -> Result<(), CoreError>` (references resolve; one settings entity at most) called by `io::open`.

- [ ] **Step 1: Failing tests** `mm_nm_round_trip` (0.000001, 1.27, -25.4, 1234.567891 round-trip exactly through JSON), `transform_matches_kicad` (pin at (0,3.81) with R90 → (3.81,0) in y-down; mirror Y then R90 per KiCad order), `entities_save_and_open_unchanged`, `save_twice_byte_identical`, `v1_file_opens_and_saves_as_v2`, `newer_format_is_refused`, `hand_edited_file_errors` (unknown `type`, instance with missing `lib`, wire on missing sheet → `invalid_file` whose message names the entity id) — Review Focus 3.
- [ ] **Step 2: Run** `cargo test -p idraft-core --test schematic_model` → FAIL (module missing).
- [ ] **Step 3: Implement** the types, migration (v1 has no entities: only bump the number) and `validate`.
- [ ] **Step 4: Run** → PASS; whole suite green.
- [ ] **Step 5: Commit** `feat(core): schematic model and project format v2`.

### Task 2: `idraft-render` — scene types and text outlines

**Files:**
- Create: `crates/idraft-render/{Cargo.toml,src/lib.rs,src/scene.rs,src/text.rs}`, `crates/idraft-render/fonts/{IBMPlexSans-Regular.ttf,LICENSE.txt}`, `crates/idraft-render/tests/text.rs`
- Modify: `crates/idraft-core/Cargo.toml` (depend on `idraft-render`), `NOTICE`

**Interfaces:**
- Produces:
  - `scene.rs`: `pub struct Scene { pub bbox: Rect, pub chunks: Vec<Chunk> }`; `pub struct Chunk { pub owner: String, pub bbox: Rect, pub prims: Vec<Prim> }`; `pub enum Prim { Line{a,b,width,role}, Arc{start,mid,end,width,role}, Circle{center,radius,width,fill,role}, Rect{a,b,width,fill,role}, Poly{points,width,fill,role}, Path{cmds: Vec<PathCmd>, fill: bool, role} }` with coordinates in nm (`[i64;2]`); `PathCmd { M, L, Q, C, Z }`; `pub enum Role` (`Wire, Bus, Junction, NoConnect, Body, BodyFill, Pin, PinName, PinNumber, Field, Label, GlobalLabel, HierLabel, Power, Text, SheetBox, SheetPin, Frame, ErcError, ErcWarning, Highlight`); `pub struct Theme { colors per Role }` with `Theme::light()` / `Theme::dark()` (values match the UI CSS tokens, defined in this task and mirrored to TS in Task 14).
  - `text.rs`: `pub struct TextStyle { size: i64 /*cap height nm*/, bold: bool, italic: bool, h: HAlign, v: VAlign, angle: Rot }`; `pub fn outline(text: &str, at: [i64;2], style: &TextStyle) -> Vec<PathCmd>`; `pub fn measure(text: &str, size: i64) -> i64` (advance width). Font loaded once (`OnceLock`); fallback faces from `fontdb::Database::load_system_fonts()` loaded lazily only when a char is missing from Plex.
- Font: convert `@ibm/plex-sans` 2.0.0 `fonts/complete/woff/IBMPlexSans-Regular.woff` to TTF once (`pip install fonttools` in the scratchpad; `ttx`/`fontTools.ttLib` `flavor=None`); commit the TTF and the package's `license.txt` as `LICENSE.txt`.

- [ ] **Step 1: Failing tests** `latin_and_cyrillic_have_outlines` ("R1 Резистор" → non-empty path, no `.notdef`), `measure_grows_with_text`, `alignment_moves_bbox` (center/right), `rotation_90_swaps_axes`, `missing_glyph_draws_box` (U+E000 private use → box path).
- [ ] **Step 2: Run** `cargo test -p idraft-render --test text` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(render): scene types and text outlines from IBM Plex Sans`.

### Task 3: Placing symbols and sheets

**Files:**
- Create: `crates/idraft-core/src/commands/sch.rs`, `crates/idraft-core/src/schematic/geom.rs`, `crates/idraft-core/tests/sch_symbols.rs`
- Modify: `crates/idraft-core/src/commands/mod.rs`

**Interfaces:**
- Consumes: `Ctx::library()` → `LibraryApi::symbol(id) -> SymbolDetails` (stage 3), model from Task 1.
- Produces:
  - `geom.rs`: `pub fn pin_points(inst: &SymbolInstance, lib: &LibSymbol) -> Vec<(String /*number*/, Pt)>` (only pins of the instance's unit/body style + unit 0); `pub fn symbol_bbox(...) -> Rect`.
  - Commands (kind `Mutating` unless noted), params mm:
    - `sch_add_sheet {name, parent?: id, at?: [mm,mm], size?: [mm,mm]}` → `{sheet_id, sheet_symbol_id?}`; the first sheet of a project (no parent) also creates `SchematicSettings`.
    - `sch_rename_sheet {sheet, name}`, `sch_set_sheet {sheet, frame?, title_block?}`, `sch_delete_sheet {sheet}` (deletes the sheet, its content, its child sheets and the sheet symbol), `sch_list_sheets` (Query) → tree.
    - `sch_add_symbol {lib_id, sheet?, at, rotation?, mirror?, unit?, properties?: {key: value}}` → `{id, reference, pins: [{number, name, at}]}`. Reuses an existing `LibSymbol` with the same `lib_id`; fields `Reference`/`Value`/`Footprint`/`Datasheet` placed like KiCad (from the library property positions). `sheet` defaults to the root sheet; with no sheet yet, creates root sheet «Root».
    - `sch_add_power {name, sheet?, at, rotation?}` → uses `power:<name>`; `not_found` lists close names.
    - `sch_set_property {id, key, value, visible?, at?}`, `sch_move {ids, delta: [mm,mm]}` (moves attached wire ends too — "drag"; `detach: true` moves only the objects), `sch_rotate {ids, angle}` (about the selection center, snapped to grid), `sch_mirror {ids, axis}`, `sch_delete {ids}`.
    - `sch_update_symbols {lib_ids?, apply: bool}` → differences per `LibSymbol`; `apply` replaces symbol data, keeps instances.

- [ ] **Step 1: Failing tests** with a fake `LibraryApi` serving fixture symbols (`crates/idraft-kicad/tests/fixtures/symbols/Basic.kicad_sym`): `add_symbol_copies_lib_symbol_once`, `add_symbol_result_has_pin_positions`, `unit_two_has_other_pins`, `move_drags_attached_wire_ends`, `move_detach_leaves_wires`, `rotate_moves_pins` and `mirror_moves_pins` (multi-unit + De Morgan — Review Focus 2), `delete_symbol_with_wires_undoes_in_one_step`, `delete_sheet_with_children_undoes_in_one_step` (Review Focus 1), `power_unknown_name_suggests`, `update_symbols_reports_and_applies`, `every_command_undo_redo` (loop over the commands of this task).
- [ ] **Step 2: Run** `cargo test -p idraft-core --test sch_symbols` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(core): place symbols, power and sheets`.

### Task 4: Wires, buses, labels and text

**Files:**
- Create: `crates/idraft-core/src/commands/sch_wire.rs`, `crates/idraft-core/tests/sch_wires.rs`

**Interfaces:**
- Produces commands: `sch_add_wire {sheet?, points: [[mm,mm]...]}` (≥2 points; each consecutive pair must be horizontal or vertical, else `invalid_params`; one `Wire` per segment; zero-length segments dropped) → `{ids, junctions}`; `sch_add_bus` (same, `BusWire`); `sch_add_bus_entry {sheet?, at, direction: "up_right"|"down_right"|"up_left"|"down_left"}`; `sch_add_junction`, `sch_add_no_connect`; `sch_add_net_label {kind, text, sheet?, at, rotation?, shape?}`; `sch_add_text`.
- Auto junction rule (used by commands here and by `sch_connect`): a new wire end that lands on the interior of another wire, or where ≥3 wire ends/pins meet, gets a `Junction`; a wire end on a wire interior also splits that wire into two (KiCad behaviour).
- Hierarchical labels and sheet pins: adding a hierarchical label on a child sheet adds a `SheetPin` with the same name and shape to its `SheetSymbol` (placed on the box edge, next free slot); deleting the last label of that name removes the pin; renaming renames. All in the same undo step.
- Bus names: `pub fn expand_bus(name: &str) -> Option<Vec<String>>` in `schematic/bus.rs`: `D[0..7]` → `D0..D7`, `{SDA SCL}` → members, `PREFIX{A B}` → `PREFIX.A`, `PREFIX.B`; label auto-increment helper `pub fn next_label(text) -> String` (`D0`→`D1`, `A9`→`A10`, no number → same).

- [ ] **Step 1: Failing tests** `diagonal_segment_rejected`, `t_on_wire_adds_junction_and_splits`, `crossing_wires_no_junction`, `three_ends_meet_junction`, `expand_bus_forms`, `next_label_increments`, `hier_label_adds_and_removes_sheet_pin`, `every_command_undo_redo`.
- [ ] **Step 2: Run** `cargo test -p idraft-core --test sch_wires` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(core): wires, buses, labels and text`.

### Task 5: Connectivity and netlist

**Files:**
- Create: `crates/idraft-core/src/schematic/connectivity.rs`, `crates/idraft-core/src/commands/sch_query.rs` (netlist part), `crates/idraft-core/tests/connectivity.rs`, `crates/idraft-core/tests/fixtures/sch/*.json` (small hand-built projects)

**Interfaces:**
- Produces: `pub struct Netlist { pub nets: Vec<Net>, pub parts: Vec<Part> }`; `Net { name, aliases: Vec<String>, pins: Vec<NetPin>, labels: Vec<EntityId>, sheets: Vec<EntityId> }`; `NetPin { symbol: EntityId, reference, pin: String, name: String, electrical: String }`; `Part { symbol, reference, value, footprint, lib_id, in_bom, on_board }`; `pub fn netlist(doc: &Document) -> Netlist`; incremental cache `pub struct Connectivity` kept in the session, invalidated per sheet from `changed` (`fn update(&mut self, doc, changed: &[Target])`), `fn net_of(&self, sheet, pt) -> Option<NetId>`.
- Rules exactly as spec §8 (endpoint coincidence; end on interior only with junction; pin end on wire end; pin–pin touching; label point anywhere on a wire; local labels per sheet; global + power by name; hierarchical label ↔ sheet pin by name; bus members via labels on wires leaving bus entries).
- Command `sch_get_netlist` (Query) → `Netlist`; nets sorted by name, pins by reference then pin number (natural order: R2 < R10).

- [ ] **Step 1: Failing tests** one fixture per rule: `endpoints_connect`, `interior_needs_junction`, `pin_on_wire_end`, `pins_touching`, `label_mid_wire`, `local_labels_per_sheet_only`, `global_and_power_join_sheets`, `hierarchical_label_to_sheet_pin`, `bus_members_via_labels`, `unnamed_net_name_like_kicad`, `name_priority_and_aliases`, `incremental_update_matches_full` (random edits, compare with `netlist()` from scratch), `natural_sort_of_references`.
- [ ] **Step 2: Run** `cargo test -p idraft-core --test connectivity` → FAIL.
- [ ] **Step 3: Implement** with an `rstar` index of wire segments and pin points per sheet; union-find per sheet, then merge by names across sheets.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(core): schematic connectivity and netlist`.

### Task 6: Queries and the scene

**Files:**
- Create: `crates/idraft-core/src/schematic/scene.rs`, `crates/idraft-core/tests/scene.rs`
- Modify: `crates/idraft-core/src/commands/sch_query.rs`

**Interfaces:**
- Consumes: `idraft_render::{Scene, Chunk, Prim, Role, text::outline}`, `idraft_kicad::view::symbol_view` (for symbol body/pin geometry; transformed per instance).
- Produces: `pub fn sheet_scene(doc: &Document, sheet: &EntityId, owners: Option<&[EntityId]>) -> Scene` (frame + title block chunk owner `frame:<sheet>`); Query commands `sch_scene {sheet, owners?}` → `Scene`, `sch_list {sheet?, types?}` → `[{id, type, summary}]`, `sch_get {id}` → entity JSON, `sch_query {sheet, at?, rect?, net?}` → ids, `sch_attached_wires {ids}` → `[{wire, end: "a"|"b"}]` (wire ends that `sch_move` would drag).
- Rendering rules: pin number/name visibility from the symbol; field text size default 1.27 mm; power symbols show their `Value`; global labels drawn with KiCad's arrow outline; junction dot diameter 0.9 mm; no-connect cross 1.27 mm.

- [ ] **Step 1: Failing tests** `symbol_chunk_matches_stage3_preview` (same prims as `symbol_view` transformed), `owners_filter_returns_only_those_chunks`, `frame_chunk_has_title_block_text`, `every_entity_type_has_a_chunk`, `attached_wires_lists_dragged_ends`, `scene_budget_500_symbols` (generated sheet: 500 symbols, 3000 wires; build ≤ 200 ms and one-owner rebuild ≤ 20 ms in release; `#[ignore]` in debug, run by CI with `--release -- --ignored`).
- [ ] **Step 2: Run** `cargo test -p idraft-core --test scene` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS (and the budget test with `--release -- --ignored`).
- [ ] **Step 5: Commit** `feat(core): sheet scene and schematic queries`.

### Task 7: `sch_connect`

**Files:**
- Create: `crates/idraft-core/src/schematic/route.rs`, `crates/idraft-core/tests/sch_connect.rs`

**Interfaces:**
- Produces: `sch_connect {from: "R1.1", to: "U1.3"}` (also `{"from": {"id": ..., "pin": "1"}}`) → `{wire_ids, junctions, via_labels: Option<String>}`; `pub fn route(obstacles: &RTree<Rect>, from: Pt, to: Pt, grid: Nm) -> Option<Vec<Pt>>` — A* on the grid, 4-neighbour, turn penalty 3 cells, symbol bodies (bbox shrunk by 0.1 mm, excluding the two pins' own stubs) are obstacles, other wires may be crossed but not overlapped, search limited to the bbox of both pins grown by 20 grid cells and 20 000 expanded nodes; path simplified to corners.
- Fallback: no path → two local labels named after the existing net of either pin, else `N$<n>` (first free), placed at the pin ends; `via_labels` holds the name. Pins on different sheets → global labels.

- [ ] **Step 1: Failing tests** `straight_when_aligned`, `l_shape_when_free`, `goes_around_a_body`, `joins_existing_net_with_junction`, `no_path_uses_labels`, `different_sheets_use_global_labels`, `pin_reference_errors` (`R9.1` unknown → `not_found`; `R1.9` → `not_found` listing R1 pins).
- [ ] **Step 2: Run** `cargo test -p idraft-core --test sch_connect` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(core): sch_connect routes pin-to-pin wires`.

### Task 8: Annotation

**Files:**
- Create: `crates/idraft-core/src/schematic/annotate.rs`, `crates/idraft-core/tests/annotate.rs`

**Interfaces:**
- Produces: `AnnotationSettings { order: "x_then_y"|"y_then_x", per_sheet_hundreds: bool }`; `pub fn next_free(doc, prefix) -> u32`; on `sch_add_symbol` a `Reference` ending in `?` gets the next free number (power and `#`-prefixed refs: `#PWR01…`, `#FLG01…` as KiCad); multi-unit parts: the next unit of an existing incomplete part keeps its number; `sch_annotate {scope: "unannotated"|"all", order?, per_sheet_hundreds?}` → `{changed: [{id, from, to}]}`.

- [ ] **Step 1: Failing tests** `placing_numbers_r1_r2`, `gaps_are_reused_only_by_annotate_all`, `order_x_then_y`, `order_y_then_x`, `per_sheet_hundreds`, `multi_unit_shares_number`, `power_gets_hash_pwr`, `annotate_is_one_undo_step`.
- [ ] **Step 2: Run** `cargo test -p idraft-core --test annotate` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(core): automatic and on-demand annotation`.

### Task 9: ERC

**Files:**
- Create: `crates/idraft-core/src/schematic/erc.rs`, `crates/idraft-core/src/commands/erc.rs`, `crates/idraft-core/tests/erc.rs`, `crates/idraft-core/tests/fixtures/erc/*.json` (one broken project per rule + one clean)

**Interfaces:**
- Produces: `ErcSettings { levels: BTreeMap<RuleId, Level>, matrix: PinMatrix, exclusions: Vec<Exclusion> }` (defaults: everything `error` except `single_pin_net`, `label_not_connected`, `wire_dangling`, `missing_footprint` = `warning`); `PinMatrix` = KiCad 10 default pin-conflict matrix over electrical types `input, output, bidirectional, tri_state, passive, free, unspecified, power_in, power_out, open_collector, open_emitter, no_connect`; `Violation { id: String /*stable hash of rule+objects*/, rule, level, sheet, at: Pt, objects: Vec<EntityId>, message: String /*English*/, params: BTreeMap<String,String> /*for i18n*/ , excluded: bool }`; `Exclusion { rule, objects, comment }`.
- Commands: `run_erc {sheet?}` (Query) → `{errors, warnings, violations}` (stored in the session for markers, not in history); `get_violations` (Query); `explain_violation {id}` (Query) → `{what, why, how_to_fix}` English; `erc_set_rules {levels?, matrix?}` (Mutating); `erc_exclude {id, comment}` / `erc_unexclude {id}` (Mutating). Explanations for UI come from i18n keys `erc.<rule>.{title,why,fix}` with `params`.

- [ ] **Step 1: Failing tests** `each_broken_fixture_finds_its_rule` (table-driven over the 12 rules), `clean_fixture_has_zero`, `pwr_flag_drives_power_net`, `multi_unit_duplicate_rule`, `levels_change_and_off_hides`, `matrix_edit_changes_result`, `exclusion_hides_and_survives_save`, `violation_ids_stable_between_runs`, `erc_budget_2000_symbols` (`#[ignore]`, release ≤ 1 s).
- [ ] **Step 2: Run** `cargo test -p idraft-core --test erc` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(core): electrical rules check`.

### Task 10: PNG, SVG and PDF writers

**Files:**
- Create: `crates/idraft-render/src/{png.rs,svg.rs,pdf.rs}`, `crates/idraft-render/tests/{output.rs,golden/}`

**Interfaces:**
- Produces: `pub fn png(scene: &Scene, area: Rect, width: u32, height: u32, theme: &Theme) -> Vec<u8>` (fit `area` into the image keeping aspect, background from theme, anti-aliased); `pub fn svg(scene: &Scene, area: Rect, theme: &Theme) -> String` (`viewBox` in mm, one `<g>` per chunk with `data-owner`); `pub fn pdf(pages: &[PdfPage], meta: &PdfMeta) -> Vec<u8>` where `PdfPage { scene, area, size_mm: [f64;2], title }`, `PdfMeta { title, author, monochrome: bool }`; outline (bookmarks) per page.

- [ ] **Step 1: Failing tests** `png_matches_golden` (a fixed scene; per-pixel diff ≤ 2 % of pixels with channel delta > 16), `svg_matches_golden` (text compare), `pdf_is_valid` (`qpdf --check` when `qpdf` is on PATH, else assert `%PDF-` header, `xref`, `trailer` and the page count), `pdf_monochrome_has_no_color_ops`, `size_limits` (4096 ok, 4097 → error from the command layer in Task 11).
- [ ] **Step 2: Run** `cargo test -p idraft-render --test output` → FAIL.
- [ ] **Step 3: Implement.** Goldens are written by the test when `IDRAFT_BLESS=1`; commit them after looking at them.
- [ ] **Step 4: Run** → PASS; CI's Linux job installs `qpdf` (apt) so `pdf_is_valid` uses it.
- [ ] **Step 5: Commit** `feat(render): PNG, SVG and PDF output`.

### Task 11: Screenshot, highlight and export commands

**Files:**
- Create: `crates/idraft-core/src/commands/view.rs`, `crates/idraft-core/src/commands/export.rs`, `crates/idraft-core/tests/view_export.rs`
- Modify: `crates/idraft-mcp-server/src/tools.rs` (image results), `crates/idraft-mcp-server/tests/*` (every tool callable), `apps/desktop/src-tauri/src/lib.rs` (highlight event)

**Interfaces:**
- Produces: `view_screenshot_2d {target: "schematic", sheet?, area?, width?, height?, theme?}` (Query) → `{image: {mime: "image/png", data: base64}, area, sheet}`; MCP maps any result holding a top-level `image` object to `Content::image` plus the rest as structured content. `view_highlight {ids?, net?, seconds?: 1..30 (default 5)}` (Query) → `{shown: bool}` — emits engine event `Highlight { ids, seconds }`; headless has no listener → `shown: false`. `export_pdf {path, sheets?, monochrome?}` (Query, writes a file) → `{path, pages}`; `export_svg {path, sheet}` → `{path}`.

- [ ] **Step 1: Failing tests** `screenshot_is_png_of_requested_size`, `screenshot_size_limit` (4097 → `invalid_params`), `screenshot_dark_differs_from_light`, `export_pdf_one_page_per_sheet`, `export_svg_writes_file`, `highlight_without_window_says_not_shown`; MCP: `screenshot_tool_returns_image_content`, and the existing every-tool-callable test covers the new tools.
- [ ] **Step 2: Run** `cargo test -p idraft-core --test view_export` and `cargo test -p idraft-mcp-server` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat: schematic screenshot, highlight, PDF and SVG export`.

### Task 12: KiCad `.kicad_sch` import

**Files:**
- Create: `crates/idraft-kicad/src/schematic.rs`, `crates/idraft-kicad/tests/schematic.rs`, `crates/idraft-kicad/tests/fixtures/sch/` (hand-written: `root.kicad_sch` + `sub.kicad_sch` + `bus.kicad_sch`, one file per object kind, `reused.kicad_sch` that uses `sub` twice, `v6.kicad_sch` version 20211123, `future.kicad_sch`), `crates/idraft-core/src/commands/import.rs`, `crates/idraft-core/tests/import_kicad.rs`

**Interfaces:**
- Produces: `idraft_kicad::schematic::{SchFile, parse_schematic(text) -> Result<SchFile, ParseError>}` (lib_symbols, symbols with instances, wires, buses, bus entries, junctions, no_connects, labels, global/hierarchical labels, sheets with pins and `Sheetfile`, text, paper, title_block; unknown nodes counted in `warnings`); command `import_kicad_schematic {path}` (kind `File`) → `{project: ProjectInfo, report: {sheets, symbols, wires, skipped: [{file, kind, count, note}], duplicated_sheets: [..], warnings}}`; refuses with `unsaved_changes` like `project_open`.
- Paths: `Sheetfile` with `\` or `/` resolved relative to the parent file; missing file → listed in `skipped`, the sheet symbol kept with an empty child sheet.

- [ ] **Step 1: Failing tests** parser: one per kind + `v6_reads`, `newer_reads_with_warning`; import: `hierarchy_imports`, `references_from_instances`, `reused_sheet_becomes_copies_with_report`, `missing_subsheet_reported` / `backslash_sheetfile` / `non_ascii_path` (Review Focus 5), `skipped_items_reported` (image, table, rule area, directive label), `netlist_of_fixture_matches_expected` (hand-written expected nets).
- [ ] **Step 2: Run** `cargo test -p idraft-kicad --test schematic` and `cargo test -p idraft-core --test import_kicad` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat: import KiCad schematics`.

### Task 13: KiCad import acceptance

**Files:**
- Create: `crates/idraft-core/tests/kicad_demos.rs` (`#[ignore]`), `scripts/kicad-demos.sh`
- Modify: `.github/workflows/ci.yml` (Linux: cache + run), `STATUS.md` notes

**Interfaces:**
- Consumes: env `IDRAFT_KICAD_DEMOS` (folder with KiCad 10.0.8 `demos/` from `gitlab.com/kicad/code/kicad/-/archive/10.0.8/kicad-10.0.8.tar.gz?path=demos`) and `IDRAFT_KICAD_NETLISTS` (folder of reference netlists).
- Reference netlists: `scripts/kicad-demos.sh` tries `kicad-cli sch export netlist --format kicadxml` (KiCad 10 from the `ppa:kicad/kicad-10.0-releases` PPA on the runner). If KiCad 10 cannot be installed, record the reason in the ledger, generate references once wherever KiCad 10 runs, and store only their sha256 plus source path in `crates/idraft-core/tests/kicad_demo_nets.json` (no KiCad files committed).
- Test: every demo root schematic imports with no error; for each, the set of nets as sets of `REF.pin` equals the reference; names equal modulo aliases.

- [ ] **Step 1: Write the test and script; run locally against downloaded demos** → expected FAIL first where import has gaps; fix the import (Task 12 code) with a fixture test per gap.
- [ ] **Step 2: Run** `IDRAFT_KICAD_DEMOS=… IDRAFT_KICAD_NETLISTS=… cargo test --release -p idraft-core --test kicad_demos -- --ignored --nocapture` → PASS.
- [ ] **Step 3: CI step** after the library acceptance; cache key `kicad-demos-10.0.8`.
- [ ] **Step 4: Commit** `test: KiCad demo projects import with KiCad's netlists`.

### Task 14: Canvas and scene store (UI)

**Files:**
- Create: `apps/desktop/src/features/schematic/{Canvas.tsx,pixiScene.ts,viewport.ts,theme.ts,hitTest.ts,keymaps.ts}`, `apps/desktop/src/stores/schematic.ts`, tests next to each
- Modify: `apps/desktop/package.json` (`pixi.js` 8.23), `apps/desktop/src/lib/ipc.ts` (TS mirrors of Scene/Prim/Role/Netlist/Violation and the new results), `SideRail.tsx` (`MainView` adds `'schematic'`, shown when a project is open; `project` view becomes the schematic), `App.tsx`

**Interfaces:**
- Produces: store `createSchematicStore(deps)` with `sheet`, `chunks: Map<owner, Chunk>`, `selection: Set<id>`, `hover`, `tool`, `violations`, `highlight`; `loadSheet(sheet)` (one `sch_scene`), `applyChanged(changed)` (refetch `sch_scene {owners}` for changed entities on this sheet, drop removed) called from the `state-changed` listener; `viewport.ts`: `worldToScreen`, `screenToWorld`, `zoomAt(point, factor)` (zoom limits 0.05–50 px/mm), `fit(bbox)`; `hitTest(chunks, pt, tolerancePx)` → owner (topmost by role order) using chunk bbox then prim distance; `keymaps.ts`: `KEYMAPS = { blender, kicad }` mapping key → action (`move, drag, rotate, mirror_x, mirror_y, delete, wire, bus, label, global_label, hier_label, power, no_connect, junction, text, add_symbol, sheet, duplicate, cancel, posture`), Blender: G/R/X|Delete/W/B/L/P/A/Ctrl+D/Esc/`/`; KiCad 10 defaults: M move, G drag, R rotate, X mirror_x, Y mirror_y, Delete, W wire, B bus, Z bus entry, L label, Ctrl+L global_label, H hier_label, P power, Q no_connect, J junction, T text, A add_symbol, S sheet, Ctrl+D duplicate, Esc, `/` posture. `theme.ts` mirrors `Theme::light/dark` colours as CSS tokens `--color-sch-*`.
- ERC markers and highlights are UI overlays drawn from `violations` / `highlight`, not scene chunks.
- Pixi: one `Graphics` per chunk inside a `Container` per role layer; renderer `autoDetectRenderer({ preference: 'webgl' })`, fallback `CanvasRenderer` when WebGL fails; device pixel ratio respected.

- [ ] **Step 1: Failing tests** (Vitest) `viewport_round_trip_and_zoom_limits`, `hit_test_picks_pin_over_body`, `apply_changed_refetches_only_owners`, `removed_entity_drops_chunk`, `keymap_presets_cover_all_actions`, `theme_tokens_match_rust` (reads a JSON exported by a Rust test `theme_json_snapshot`).
- [ ] **Step 2: Run** `pnpm --filter desktop test` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS; `npx tsc -b`, `pnpm lint`.
- [ ] **Step 5: Commit** `feat(ui): schematic canvas with Pixi.js`.

### Task 15: Editing tools (UI)

**Files:**
- Create: `apps/desktop/src/features/schematic/tools/{select.ts,place.ts,wire.ts,label.ts,simple.ts}`, `Toolbar.tsx`, `PropertiesPanel.tsx`, `AddSymbolDialog.tsx`, tests
- Modify: `apps/desktop/src/features/library/ItemCard.tsx` («Поставить на схему» button, drag source), locales

**Interfaces:**
- Consumes: store and keymaps from Task 14; commands from Tasks 3–8.
- Produces: tool state machines (pure functions `(state, event) → {state, overlay, command?}`), so they test without Pixi; overlay prims drawn by the canvas. Wire tool: 90° posture toggled by `/`; ends on a pin or double-click; label tool auto-increments via `next_label` rule mirrored in TS; drag = local overlay + `sch_attached_wires` for rubber-band preview, one `sch_move` at the end (on `busy` → toast + `loadSheet` — Review Focus 4); place from library: bundle hit fills `Value`/`Footprint`; multi-unit: next click places next unit; F2 inline edit of Reference/Value/Footprint; Ctrl+C/V/D via `sch_get` → JSON in app clipboard → re-add commands in one transaction.

- [ ] **Step 1: Failing tests** `wire_tool_makes_l_segments_and_posture_toggles`, `wire_tool_ends_on_pin`, `drag_sends_one_move`, `drag_busy_reloads_sheet`, `place_bundle_fills_value_and_footprint`, `multi_unit_next_click_next_unit`, `label_auto_increment`, `paste_is_one_undo_step`, `escape_cancels_gesture`, `properties_panel_edits_fields`.
- [ ] **Step 2: Run** `pnpm --filter desktop test` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(ui): schematic editing tools`.

### Task 16: Sheets, ERC panel, annotation, import/export (UI)

**Files:**
- Create: `apps/desktop/src/features/schematic/{SheetTree.tsx,ErcPanel.tsx,AnnotateDialog.tsx,ImportReport.tsx,ExportDialog.tsx}`, tests
- Modify: `SettingsDialog.tsx` (keymap preset, grid), menus/palette labels, locales (`sch.*`, `erc.<rule>.{title,why,fix}` for all 12 rules), `useProjectActions.ts` (import, export)

**Interfaces:**
- Produces: sheet tree (double-click opens, Backspace → parent); ERC panel («Проверить», list grouped by level, click → fit + select, «Так задумано» with comment, the honesty sentence from spec §9); highlight: Alt+click net, agent `changed` flash 3 s, `Highlight` events; annotation dialog (scope, order, per-sheet hundreds); import KiCad (file dialog → report dialog); export PDF/SVG dialog.

- [ ] **Step 1: Failing tests** `sheet_tree_navigates`, `erc_panel_groups_and_jumps`, `exclude_needs_comment`, `honesty_text_shown`, `annotate_dialog_sends_options`, `import_report_lists_skipped`, `agent_changes_flash`, `every_rule_has_three_language_texts`.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(ui): sheets, ERC panel, annotation, import and export`.

### Task 17: End-to-end checks

**Files:**
- Create: `crates/idraft-mcp-server/tests/agent_schematic.rs`, `e2e/specs/schematic.e2e.ts`, `apps/desktop/src/features/schematic/perf.test.ts` (FPS report only)
- Modify: `e2e/wdio.conf.ts`, `.github/workflows/ci.yml` (release budget tests `-- --ignored` for `scene`, `erc` budgets; `qpdf`)

**Interfaces:**
- Consumes: everything above; the KiCad fixture library server from stage 3 (`e2e/support/kicadServer.ts`) extended with `power` symbols in the fixtures.
- Agent test (real MCP client over HTTP): new project → `sch_add_symbol` LDO, 2 capacitors, LED, resistor, connector, power symbols → `sch_connect` everything → `run_erc` = 0 errors → `sch_get_netlist` has the expected nets → `view_screenshot_2d` is a PNG → `export_pdf` file exists and passes `qpdf --check`.
- e2e: open the library, place two parts from cards, wire them, ERC shows 0 errors, save, reopen, same scene (chunk owners equal).

- [ ] **Step 1: Write the tests; run** → FAIL where gaps exist; fix in the owning task's code with a unit test per gap.
- [ ] **Step 2: Run** `cargo test -p idraft-mcp-server --test agent_schematic` and `xvfb-run -a pnpm e2e` (after `pnpm tauri build --debug --no-bundle`) → PASS three times in a row.
- [ ] **Step 3: Commit** `test: agent and UI schematic end to end`.

### Task 18: Docs, screenshots, status

**Files:**
- Modify: `STATUS.md`/`STATUS.ru.md` (stage 4 done / known issues / next: stage 5), `README.md`/`README.ru.md`, `docs/ARCHITECTURE.md`/`.ru.md` (§11 Schematic: model, connectivity, scene pipeline, render crate, import), `docs/agents/getting-started` resource text (schematic workflow), `NOTICE` (Pixi.js MIT, IBM Plex OFL-1.1, rstar, tiny-skia, ttf-parser, fontdb, pdf-writer), `docs/screenshots/stage4/` (editor light en, editor dark ru with ERC panel, sheet tree with hierarchy, imported KiCad demo, agent screenshot PNG as returned)

- [ ] **Step 1: Write docs; take screenshots** with the demo script (copy of `demo3.sh`).
- [ ] **Step 2: Run** the whole suite, lint, fmt, clippy → green.
- [ ] **Step 3: Commit** `docs: stage 4 schematic`.
