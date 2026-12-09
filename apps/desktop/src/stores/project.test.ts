import { describe, expect, it, vi } from 'vitest';
import type { EngineState } from '../lib/ipc';
import { createProjectStore, type ProjectDeps } from './project';

const empty: EngineState = {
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

function deps(overrides: Partial<ProjectDeps> = {}): ProjectDeps {
  return {
    execute: vi.fn(async () => ({})),
    getState: vi.fn(async () => empty),
    notifyError: vi.fn(),
    ...overrides,
  };
}

describe('project store', () => {
  it('refresh loads the engine state', async () => {
    const d = deps();
    const store = createProjectStore(d);
    await store.getState().refresh();
    expect(store.getState().state).toEqual(empty);
  });

  it('run returns the result and refreshes state', async () => {
    const d = deps({ execute: vi.fn(async () => ({ path: '/a.idraft' })) });
    const store = createProjectStore(d);
    const r = await store.getState().run('project_save', { path: '/a.idraft' });
    expect(d.execute).toHaveBeenCalledWith('project_save', { path: '/a.idraft' });
    expect(r).toEqual({ ok: true, value: { path: '/a.idraft' } });
    expect(d.getState).toHaveBeenCalled();
  });

  it('run maps CoreError.code to an errors.<code> toast key', async () => {
    const err = { code: 'invalid_file', message: 'not an IDraft file' };
    const d = deps({ execute: vi.fn(async () => Promise.reject(err)) });
    const store = createProjectStore(d);
    const r = await store.getState().run('project_open', { path: '/x' });
    expect(r).toEqual({ ok: false, error: err });
    expect(d.notifyError).toHaveBeenCalledWith('errors.invalid_file', 'not an IDraft file');
  });

  it('run reports unexpected failures with a generic key', async () => {
    const d = deps({ execute: vi.fn(async () => Promise.reject(new Error('boom'))) });
    const store = createProjectStore(d);
    const r = await store.getState().run('project_info');
    expect(r.ok).toBe(false);
    expect(d.notifyError).toHaveBeenCalledWith('errors.unexpected', 'boom');
  });
});
