import { describe, expect, it, vi } from 'vitest';
import type { ActivityEntry, EngineState, McpStatus } from '../lib/ipc';
import { createAgentStore, FEED_LEN, indicatorState, WORKING_MS } from './agent';

const engine: EngineState = {
  project: null,
  can_undo: false,
  can_redo: false,
  undo_label: null,
  redo_label: null,
  transaction_open: false,
  transaction_owner: null,
  undo_origin: null,
  redo_origin: null,
};

const status = (over: Partial<McpStatus> = {}): McpStatus => ({
  enabled: true,
  port: 7777,
  running: true,
  error: null,
  token: 't',
  clients: [],
  recent: [],
  ...over,
});

const call = (client: string, tool: string, at_ms = 1): ActivityEntry => ({
  at_ms,
  client,
  tool,
  params: {},
  ok: true,
  error_code: null,
});

describe('indicatorState', () => {
  const now = 100_000;
  it('shows each state', () => {
    expect(indicatorState(null, engine, null, now).state).toBe('off');
    expect(
      indicatorState(status({ enabled: false, running: false }), engine, null, now).state,
    ).toBe('off');
    expect(
      indicatorState(status({ running: false, error: 'port_in_use' }), engine, null, now),
    ).toEqual({ state: 'port_in_use', port: 7777 });
    expect(indicatorState(status({ running: false, error: 'io' }), engine, null, now).state).toBe(
      'error',
    );
    expect(indicatorState(status(), engine, null, now).state).toBe('idle');
    const two = status({
      clients: [
        { client: 'claude-code', last_seen_ms: 1, connected: true },
        { client: 'cursor', last_seen_ms: 1, connected: true },
        { client: 'old', last_seen_ms: 1, connected: false },
      ],
    });
    expect(indicatorState(two, engine, null, now)).toEqual({
      state: 'connected',
      client: 'claude-code, cursor',
    });
    expect(
      indicatorState(two, engine, { at: now - WORKING_MS + 1, client: 'cursor' }, now),
    ).toEqual({ state: 'working', client: 'cursor' });
    expect(indicatorState(two, engine, { at: now - WORKING_MS, client: 'cursor' }, now).state).toBe(
      'connected',
    );
    const owned = {
      ...engine,
      transaction_open: true,
      transaction_owner: { kind: 'agent' as const, session: 'claude-code' },
    };
    expect(indicatorState(two, owned, null, now)).toEqual({
      state: 'working',
      client: 'claude-code',
    });
  });
});

describe('agent store', () => {
  it('refresh loads status and its feed', async () => {
    const s = status({ recent: [call('a', 'undo')] });
    const store = createAgentStore({ status: vi.fn(async () => s), now: () => 5 });
    await store.getState().refresh();
    expect(store.getState().status).toEqual(s);
    expect(store.getState().recent).toEqual(s.recent);
  });

  it('push appends, caps the feed and marks the client connected and working', async () => {
    const store = createAgentStore({ status: async () => status(), now: () => 42 });
    await store.getState().refresh();
    for (let i = 0; i < FEED_LEN + 5; i++) store.getState().push(call('cursor', 'undo', i));
    const { recent, status: st, lastCall } = store.getState();
    expect(recent).toHaveLength(FEED_LEN);
    expect(recent[0].at_ms).toBe(5);
    expect(st?.clients).toEqual([
      { client: 'cursor', last_seen_ms: FEED_LEN + 4, connected: true },
    ]);
    expect(lastCall).toEqual({ at: 42, client: 'cursor' });
  });
});
