// Typed wrappers around the Tauri IPC commands exposed by `src-tauri/src/ipc.rs`.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export const ERROR_CODES = [
  'unknown_command',
  'invalid_params',
  'no_project',
  'nothing_to_undo',
  'nothing_to_redo',
  'transaction_open',
  'no_transaction',
  'no_path',
  'io',
  'invalid_file',
  'format_too_new',
  'not_found',
  'busy',
  'transaction_aborted',
  'unsaved_changes',
  'no_libraries',
  'network',
  'library_unavailable',
  'unexpected',
] as const;

export type ErrorCode = (typeof ERROR_CODES)[number];

export interface CoreError {
  code: ErrorCode;
  message: string;
}

export type CommandKind = 'mutating' | 'query' | 'history' | 'file' | 'library' | 'library_query';

export interface CommandInfo {
  id: string;
  kind: CommandKind;
  description: string;
  params_schema: JsonSchema;
  result_schema: JsonSchema;
}

export interface JsonSchema {
  type?: string | string[];
  properties?: Record<string, JsonSchema>;
  required?: string[];
  description?: string;
  default?: unknown;
  [key: string]: unknown;
}

export interface ProjectInfo {
  id: string;
  name: string;
  path: string | null;
  dirty: boolean;
  format_version: number;
}

export interface EngineState {
  project: ProjectInfo | null;
  can_undo: boolean;
  can_redo: boolean;
  undo_label: string | null;
  redo_label: string | null;
  transaction_open: boolean;
  transaction_owner: Origin | null;
  undo_origin: Origin | null;
  redo_origin: Origin | null;
}

export type Origin =
  { kind: 'human' } | { kind: 'agent'; session: string } | { kind: 'plugin'; id: string };

export type Target = { kind: 'meta' } | { kind: 'entity'; id: string };

export interface StateChanged {
  state: EngineState;
  changed: Target[];
  /** Who ran the command: the person, an agent or a plugin. */
  origin: Origin;
  command: string;
  ok: boolean;
}

/** One MCP call by an agent (the agent panel's feed). */
export interface ActivityEntry {
  at_ms: number;
  client: string;
  tool: string;
  params: unknown;
  ok: boolean;
  error_code: string | null;
}

export interface ClientPresence {
  client: string;
  last_seen_ms: number;
  /** Sent a request within the last 2 minutes. */
  connected: boolean;
}

export interface McpStatus {
  enabled: boolean;
  port: number;
  running: boolean;
  error: 'port_in_use' | 'io' | null;
  token: string;
  clients: ClientPresence[];
  recent: ActivityEntry[];
}

/** Result of the `agent_changes_summary` command. */
export interface RevertPlan {
  steps: number;
  targets: Target[];
  /** Changed again by the person after the agent; left as they are. */
  conflicts: Target[];
}

export interface AppInfo {
  version: string;
  official: boolean;
  package: string | null;
  platform: string;
}

export function isCoreError(e: unknown): e is CoreError {
  return typeof e === 'object' && e !== null && 'code' in e && 'message' in e;
}

export function executeCommand<T = unknown>(id: string, params: object = {}): Promise<T> {
  return invoke<T>('execute_command', { id, params });
}

export function listCommands(): Promise<CommandInfo[]> {
  return invoke<CommandInfo[]>('list_commands');
}

export function getState(): Promise<EngineState> {
  return invoke<EngineState>('get_state');
}

export function appInfo(): Promise<AppInfo> {
  return invoke<AppInfo>('app_info');
}

export function onStateChanged(cb: (e: StateChanged) => void): Promise<UnlistenFn> {
  return listen<StateChanged>('state-changed', (event) => cb(event.payload));
}

export function onAgentActivity(cb: (e: ActivityEntry) => void): Promise<UnlistenFn> {
  return listen<ActivityEntry>('agent-activity', (event) => cb(event.payload));
}

export function mcpStatus(): Promise<McpStatus> {
  return invoke<McpStatus>('mcp_status');
}

export function mcpSet(enabled: boolean, port: number): Promise<McpStatus> {
  return invoke<McpStatus>('mcp_set', { enabled, port });
}

export function mcpNewToken(): Promise<McpStatus> {
  return invoke<McpStatus>('mcp_new_token');
}

export type McpClient = 'claude_code' | 'claude_desktop' | 'cursor' | 'gemini_cli' | 'codex_cli';

/** One tab of the "Connect AI" dialog. */
export interface ClientSettings {
  client: McpClient;
  kind: 'command' | 'json' | 'toml';
  text: string;
  /** Where the client keeps these settings, if in a file. */
  target_file: string | null;
  /** IDraft can write them itself (Claude Desktop, Cursor). */
  installable: boolean;
}

export interface InstallReport {
  file: string;
  backup: string | null;
  replaced: boolean;
}

/** Rejection of `connect_install`. */
export interface ConnectError {
  code: 'unsupported' | 'invalid_file' | 'io';
  message?: string;
}

export function connectSnippets(): Promise<ClientSettings[]> {
  return invoke<ClientSettings[]>('connect_snippets');
}

export function connectInstall(client: McpClient): Promise<InstallReport> {
  return invoke<InstallReport>('connect_install', { client });
}

/** Rolls back the transaction an agent left open (the busy banner's button). */
export function abortTransaction(): Promise<void> {
  return invoke('abort_transaction');
}

/** Fired by the shell when the window is closed while the project has unsaved changes. */
export function onCloseRequested(cb: () => void): Promise<UnlistenFn> {
  return listen('close-requested', () => cb());
}

export function confirmClose(): Promise<void> {
  return invoke('confirm_close');
}

export type Verdict =
  | { status: 'verified' }
  | { status: 'mismatch'; actual: string }
  | { status: 'unknown_version' }
  | { status: 'unchecked'; reason: string }
  | { status: 'unofficial' };

/** True when the installed files are not the official release (red warning). */
export function isTampered(v: Verdict | null): boolean {
  return v?.status === 'mismatch' || v?.status === 'unknown_version';
}

export function integrityStatus(): Promise<Verdict> {
  return invoke<Verdict>('integrity_status');
}

export function onIntegrityChecked(cb: (v: Verdict) => void): Promise<UnlistenFn> {
  return listen<Verdict>('integrity-checked', (event) => cb(event.payload));
}

export interface UpdateInfo {
  version: string;
  notes: string | null;
  can_auto_install: boolean;
  release_url: string;
}

export function updateCheck(): Promise<UpdateInfo | null> {
  return invoke<UpdateInfo | null>('update_check');
}

/** Rejects with a code translated as `update.errors.<code>`. */
export function updateInstall(): Promise<void> {
  return invoke('update_install');
}

// ---- Component libraries (mirrors `idraft_core::library`) ----

export type SourceKind = 'official' | 'kicad_install' | 'folder';
export type SourceState = 'ready' | 'indexing' | 'missing' | 'failed';

export interface SourceInfo {
  id: number;
  kind: SourceKind;
  label: string;
  path: string | null;
  version: string | null;
  symbols: number;
  footprints: number;
  state: SourceState;
  /** A newer official version, for the official source only. */
  update_available: string | null;
  /** License text shipped with the library, if any. */
  license: string | null;
}

export type JobKind = 'install_official' | 'add_folder' | 'refresh' | 'fetch_model';
export type JobState = 'queued' | 'running' | 'done' | 'failed';

export interface SkippedFile {
  path: string;
  error: string;
}

export interface JobStatus {
  id: number;
  kind: JobKind;
  state: JobState;
  /** 0..1 */
  progress: number;
  message: string | null;
  symbols: number;
  footprints: number;
  skipped: SkippedFile[];
  error: string | null;
}

export interface LibraryOverview {
  sources: SourceInfo[];
  jobs: JobStatus[];
  detected_kicad: string[];
  models_dir: string;
}

export type ItemKind = 'part' | 'symbol' | 'footprint';

export interface SearchRequest {
  query: string;
  kind?: ItemKind;
  library?: string;
  package?: string;
  limit?: number;
  offset?: number;
}

export interface SearchHit {
  kind: ItemKind;
  symbol_id: string | null;
  footprint_id: string | null;
  value: string | null;
  title: string;
  description: string;
  library: string;
  package: string | null;
  params: string[];
}

export interface ParsedQueryInfo {
  category: string | null;
  value: string | null;
  package: string | null;
  text: string[];
}

export interface SearchResponse {
  hits: SearchHit[];
  total: number;
  query: ParsedQueryInfo;
}

export type Fill = 'none' | 'outline' | 'background' | 'color';
export type Pt = [number, number];

/** Preview geometry: millimetres, y axis down. */
export type ViewItem =
  | { type: 'line'; a: Pt; b: Pt; width: number; role: string }
  | { type: 'rect'; a: Pt; b: Pt; width: number; fill: Fill; role: string }
  | { type: 'circle'; center: Pt; radius: number; width: number; fill: Fill; role: string }
  | { type: 'arc'; start: Pt; mid: Pt; end: Pt; width: number; role: string }
  | { type: 'poly'; points: Pt[]; width: number; fill: Fill; role: string }
  | { type: 'text'; at: Pt; text: string; size: number; angle: number; role: string }
  | {
      type: 'pin';
      a: Pt;
      b: Pt;
      number: string;
      name: string;
      number_visible: boolean;
      name_visible: boolean;
      role: string;
    }
  | {
      type: 'pad';
      at: Pt;
      size: Pt;
      angle: number;
      shape: string;
      number: string;
      drill: number | null;
      role: string;
    };

export interface View {
  /** [min_x, min_y, max_x, max_y]; all zero when empty. */
  bbox: [number, number, number, number];
  items: ViewItem[];
}

export interface Property {
  key: string;
  value: string;
  at: [number, number, number] | null;
  hidden: boolean;
}

export interface SymbolPin {
  electrical: string;
  shape: string;
  at: [number, number, number];
  length: number;
  name: string;
  number: string;
  hidden: boolean;
}

export interface SymbolUnit {
  unit: number;
  body_style: number;
  pins: SymbolPin[];
}

export interface KicadSymbol {
  name: string;
  extends: string | null;
  properties: Property[];
  power: boolean;
  units: SymbolUnit[];
}

export interface UnitView {
  unit: number;
  body_style: number;
  view: View;
}

export interface SymbolDetails {
  id: string;
  library: string;
  symbol: KicadSymbol;
  views: UnitView[];
}

export interface FootprintPad {
  number: string;
  kind: string;
  shape: string;
}

export interface KicadFootprint {
  name: string;
  description: string;
  tags: string;
  attributes: string[];
  properties: Property[];
  pads: FootprintPad[];
}

export type ModelState =
  | { state: 'no_model' }
  | { state: 'available'; path: string }
  | { state: 'downloadable' }
  | { state: 'not_in_library' };

export interface FootprintDetails {
  id: string;
  library: string;
  footprint: KicadFootprint;
  view: View;
  model: ModelState;
}

export interface ModelFetch {
  path: string | null;
  job_id: number | null;
}

export interface JobStarted {
  job_id: number;
}

// ---- Schematic scene (mirrors `idraft_render::scene` and the sch_* results) ----

/** A point in nanometres, y down. */
export type Pn = [number, number];

export const ROLES = [
  'frame',
  'sheet_box',
  'body_fill',
  'body',
  'wire',
  'bus',
  'junction',
  'no_connect',
  'pin',
  'pin_name',
  'pin_number',
  'field',
  'label',
  'global_label',
  'hier_label',
  'power',
  'sheet_pin',
  'text',
  'erc_error',
  'erc_warning',
  'highlight',
] as const;

/** What a primitive is; decides its colour and layer (later roles on top). */
export type Role = (typeof ROLES)[number];

export type SceneFill = 'none' | 'solid' | 'background';

/** `["M", x, y]`, `["L", x, y]`, `["Q", cx, cy, x, y]`, `["C", …6]`, `["Z"]`. */
export type PathCmd = [string, ...number[]];

export type Prim =
  | { k: 'line'; a: Pn; b: Pn; w: number; role: Role }
  | { k: 'arc'; start: Pn; mid: Pn; end: Pn; w: number; role: Role }
  | { k: 'circle'; c: Pn; r: number; w: number; fill: SceneFill; role: Role }
  | { k: 'rect'; a: Pn; b: Pn; w: number; fill: SceneFill; role: Role }
  | { k: 'poly'; pts: Pn[]; w: number; fill: SceneFill; role: Role }
  | { k: 'path'; d: PathCmd[]; w: number; fill: SceneFill; role: Role };

export interface Bbox {
  min: Pn;
  max: Pn;
}

/** The primitives of one object; `owner` is its id, or `frame:<sheet>`. */
export interface Chunk {
  owner: string;
  bbox: Bbox;
  prims: Prim[];
}

export interface Scene {
  bbox: Bbox;
  chunks: Chunk[];
}

export type Frame = 'A4' | 'A3' | 'A2' | 'Letter';

export interface SheetInfo {
  id: string;
  name: string;
  page: number;
  parent: string | null;
  /** 0 for the root sheet. */
  depth: number;
  frame: Frame;
}

export type ErcLevel = 'error' | 'warning' | 'off';

export interface Violation {
  id: string;
  rule: string;
  level: ErcLevel;
  sheet: string;
  /** Millimetres. */
  at: [number, number];
  objects: string[];
  message: string;
  params: Record<string, string>;
  excluded: boolean;
}

export interface ErcReport {
  errors: number;
  warnings: number;
  violations: Violation[];
}

/** What `import_kicad_schematic` brought in and left out. */
export interface ImportReport {
  sheets: number;
  symbols: number;
  wires: number;
  skipped: { file: string; kind: string; count: number; note: string }[];
  /** Sheets used more than once; each use became its own copy. */
  duplicated_sheets: { file: string; copies: number }[];
  warnings: string[];
}

export interface ImportResult {
  project: ProjectInfo;
  report: ImportReport;
}

/** The window shows these objects for a while (`view_highlight`). */
export interface HighlightRequest {
  ids: string[];
  seconds: number;
}

export function onHighlight(cb: (h: HighlightRequest) => void): Promise<UnlistenFn> {
  return listen<HighlightRequest>('highlight', (event) => cb(event.payload));
}
