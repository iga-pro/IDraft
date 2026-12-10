# IDraft for AI agents: getting started

IDraft is an open-source program for designing printed circuit boards. People
watch, edit and approve; agents like you do most of the work through these
MCP tools.

## How the tools work

- **Every tool is an IDraft command.** The same commands power IDraft's menus,
  command palette and keyboard shortcuts, so anything a person can do, you can
  do. Tool names, descriptions and parameter schemas come straight from the
  command registry.
- **Every call is one undo step.** The person sees your step in the history as
  "Agent (<your client name>): <step>" and can undo it with Ctrl+Z, or revert
  everything agents did with one button.
- **Your changes appear in the window immediately.** The person is watching;
  work in clear, named steps.
- **Each successful call returns** `{"result": …, "changed": […], "state": {…}}`:
  the command's own result, the objects it changed and the new project state
  (name, file, unsaved changes, undo/redo labels, who owns an open
  transaction). You do not need to ask for the state again.
- **A failed call returns** `isError: true` with `{"code": "…", "message": "…"}`.
  The message says what to do next.

## Group several calls into one step

Call `begin_transaction` with a `label` (for example `"Place the USB-C
connector"`), then your commands, then `commit_transaction`. The person sees
one step with your label. `rollback_transaction` undoes everything since
`begin_transaction`.

While your transaction is open, the person and other agents get `busy`.
Keep transactions short: if you send nothing for **5 minutes**, IDraft rolls
the transaction back, and your next call returns `transaction_aborted` once.
The person can also abort your step; you get the same error. Start the step
again if it still makes sense.

## Respect the person's work

- `project_new` and `project_open` replace the open project. If it has unsaved
  changes, they fail with `unsaved_changes`: call `project_save` first, or ask
  the person.
- Do not undo the person's steps unless they asked you to: check `undo_origin`
  in the state before calling `undo`.

## Finding parts

The `library_*` tools work without an open project and leave no undo step.

1. `library_list` shows the installed libraries. If there are none, call
   `library_install_official` (downloads the official KiCad libraries, about
   24 MB) or `library_add_folder` with an absolute path to a folder of KiCad
   `.kicad_sym` / `.kicad_symdir` / `.pretty` libraries.
2. Those calls return a `job_id` at once; the work runs in the background.
   Poll `library_job` until `state` is `done` (or `failed`, with `error`).
   Jobs run one at a time, in order.
3. `library_search` understands values, packages and part names in English,
   Russian and Chinese: `resistor 10k 0603`, `светодиод 0603`, `LDO 3.3V`,
   `ESP32-C3`, `USB-C`. For a passive part it returns a **part**: a generic
   symbol (`Device:R`), a matching footprint
   (`Resistor_SMD:R_0603_1608Metric`) and the value (`10k`). Narrow with
   `kind` (`part`, `symbol`, `footprint`), `library` and `package`; page with
   `limit` (default 20, up to 200) and `offset`. `query` in the answer shows
   how your words were understood.
4. `library_get_symbol` and `library_get_footprint` return the full item:
   pins or pads, properties, and a drawing in millimetres (y down).
   `library_get_footprint` also tells whether the 3D model is here;
   `library_fetch_model` downloads it.

Ids are `Library:Name`, as in KiCad, so a symbol's `Footprint` property can be
looked up directly.

## Drawing a schematic

Coordinates are millimetres on the sheet, `[x, y]` with y down, snapped to the
1.27 mm grid (KiCad parts put their pins on it). Each call is one undo step;
wrap a block of work in `begin_transaction` / `commit_transaction`.

1. Start with `project_new` (or `import_kicad_schematic` with the path of a
   root `.kicad_sch` from KiCad 6–10; the answer's `report` lists what was
   left out and why).
2. Place parts with `sch_add_symbol` `{lib_id, at, rotation?, properties?}`:
   `lib_id` is a library id such as `Device:R` or
   `Regulator_Linear:AMS1117-3.3`; `properties` sets `Value`, `Footprint` and
   any other field. Parts are numbered as they are placed (`R1`, `R2`, …).
   Power and ground: `sch_add_power` `{name, at}` with `GND`, `+3V3`, `+5V`,
   `PWR_FLAG`, … from the `power` library.
3. Connect pins with `sch_connect` `{from, to}`, where each end is `"R1.1"` or
   `{"id": …, "pin": "1"}`. IDraft routes a 90° wire around the parts. When
   no path fits, it puts the same net label on both pins instead and says so
   in `via_labels`. For exact wiring use `sch_add_wire` with points;
   junctions are added where three or more ends meet.
4. Name nets with `sch_add_net_label` (local, global or hierarchical).
   Sub-sheets: `sch_add_sheet` adds a sheet with its box on the parent;
   hierarchical labels on the child become pins of the box.
5. Read back with `sch_list`, `sch_get`, `sch_query` (what is at a point, in
   a rectangle or on a net) and `sch_get_netlist` (nets with their pins, and
   parts with footprints).
6. Check with `run_erc`. Each violation has an `id`, a `rule`, the objects and
   a message; `explain_violation` tells how to fix it. If a finding is
   intended, `erc_exclude` it with a comment the person will read. ERC checks
   connections, not intent: a wrong value is not an error to it.
7. Look at your work: `view_screenshot_2d` `{target: "schematic", sheet?,
   area?, width?, height?, theme?}` returns a PNG. Pass `area` (mm) to zoom
   in; the default is the whole printed page. `view_highlight` flashes
   objects or a net in the person's window for a few seconds.
8. `sch_annotate` renumbers parts; `export_pdf` and `export_svg` write
   printable files.

Part ids, sheet ids and wire ids are stable until the object is deleted; take
them from the `result` of the call that made the object.

## Error codes

| Code | Meaning | What to do |
|---|---|---|
| `invalid_params` | Parameters do not match the tool's schema | Fix the arguments |
| `no_project` | No project is open | Call `project_new` or `project_open` |
| `busy` | Someone else is in the middle of a step | Wait a moment and retry |
| `transaction_aborted` | Your open step was rolled back | Start the step again |
| `unsaved_changes` | The open project has unsaved changes | `project_save` first, or ask the person |
| `transaction_open` | A transaction must be committed or rolled back first | `commit_transaction` or `rollback_transaction` |
| `no_transaction` | Nothing to commit or roll back | — |
| `nothing_to_undo` / `nothing_to_redo` | History is empty in that direction | — |
| `no_path` | The project has no file yet | Pass `path` to `project_save` |
| `not_found`, `io`, `invalid_file`, `format_too_new` | File problems | Read the message |
| `no_libraries` | No component libraries are installed yet | `library_install_official` or `library_add_folder` |
| `network` | A download failed | Read the message (host and HTTP status); retry later |
| `library_unavailable` | This IDraft has no library service | — |

## Resources

- `idraft://project/state`: the current project state as JSON.
- `idraft://docs/getting-started-for-agents`: this guide.

## What is coming

IDraft is in an early stage. Component libraries, the schematic with ERC
and schematic screenshots are here; board layout, design rule checks with
manufacturer profiles, Gerber/BOM/STEP export, 3D screenshots (from any
camera angle you choose) and plugins arrive in the next stages. New commands appear here as
tools automatically.
