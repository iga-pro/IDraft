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

## Resources

- `idraft://project/state`: the current project state as JSON.
- `idraft://docs/getting-started-for-agents`: this guide.

## What is coming

IDraft is in an early stage. Schematic editing with ERC, board layout, design
rule checks with manufacturer profiles, Gerber/BOM/STEP export, 2D and 3D
screenshots for you to look at your work (including any camera angle you
choose), and plugins arrive in the next stages. New commands appear here as
tools automatically.
