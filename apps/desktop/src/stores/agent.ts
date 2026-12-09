import { createStore, useStore } from 'zustand';
import { mcpStatus, type ActivityEntry, type EngineState, type McpStatus } from '../lib/ipc';

/** Same as the shell's feed length. */
export const FEED_LEN = 200;
/** The indicator shows "working" this long after an agent's call. */
export const WORKING_MS = 1500;

export type IndicatorView =
  | { state: 'off' }
  | { state: 'port_in_use'; port: number }
  | { state: 'error' }
  | { state: 'idle' }
  | { state: 'connected'; client: string }
  | { state: 'working'; client: string };

export interface LastCall {
  /** `now()` when the call arrived. */
  at: number;
  client: string;
}

export function indicatorState(
  status: McpStatus | null,
  engine: EngineState | null,
  lastCall: LastCall | null,
  now: number,
): IndicatorView {
  if (!status || !status.enabled) return { state: 'off' };
  if (status.error === 'port_in_use') return { state: 'port_in_use', port: status.port };
  if (status.error || !status.running) return { state: 'error' };
  const owner = engine?.transaction_owner;
  if (owner?.kind === 'agent') return { state: 'working', client: owner.session };
  if (lastCall && now - lastCall.at < WORKING_MS) {
    return { state: 'working', client: lastCall.client };
  }
  const connected = status.clients.filter((c) => c.connected).map((c) => c.client);
  if (connected.length > 0) return { state: 'connected', client: connected.join(', ') };
  return { state: 'idle' };
}

export interface AgentDeps {
  status(): Promise<McpStatus>;
  now(): number;
}

export interface AgentState {
  status: McpStatus | null;
  /** Oldest first, like the shell's feed. */
  recent: ActivityEntry[];
  lastCall: LastCall | null;
  refresh(): Promise<void>;
  setStatus(s: McpStatus): void;
  push(entry: ActivityEntry): void;
}

export function createAgentStore(deps: AgentDeps) {
  return createStore<AgentState>()((set) => ({
    status: null,
    recent: [],
    lastCall: null,
    async refresh() {
      const status = await deps.status();
      set({ status, recent: status.recent });
    },
    setStatus(status) {
      set({ status, recent: status.recent });
    },
    push(entry) {
      set((s) => {
        const others = (s.status?.clients ?? []).filter((c) => c.client !== entry.client);
        const presence = { client: entry.client, last_seen_ms: entry.at_ms, connected: true };
        return {
          recent: [...s.recent, entry].slice(-FEED_LEN),
          lastCall: { at: deps.now(), client: entry.client },
          status: s.status && { ...s.status, clients: [...others, presence] },
        };
      });
    },
  }));
}

export type AgentStore = ReturnType<typeof createAgentStore>;

let appStore: AgentStore | null = null;

export function agentStore(): AgentStore {
  appStore ??= createAgentStore({ status: mcpStatus, now: () => Date.now() });
  return appStore;
}

export function useAgent<T>(selector: (s: AgentState) => T): T {
  return useStore(agentStore(), selector);
}
