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
