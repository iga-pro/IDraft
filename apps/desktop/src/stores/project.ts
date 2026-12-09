import { createStore, useStore } from 'zustand';
import {
  executeCommand,
  getState,
  isCoreError,
  type CoreError,
  type EngineState,
} from '../lib/ipc';
import { pushToast } from './toasts';

export type RunResult<T> = { ok: true; value: T } | { ok: false; error: CoreError };

export interface ProjectDeps {
  execute(id: string, params: object): Promise<unknown>;
  getState(): Promise<EngineState>;
  /** Shows an error to the person: translation key plus the core's detail message. */
  notifyError(key: string, detail: string): void;
}

export interface ProjectState {
  state: EngineState | null;
  refresh(): Promise<void>;
  setState(s: EngineState): void;
  run<T = unknown>(id: string, params?: object): Promise<RunResult<T>>;
}

export function createProjectStore(deps: ProjectDeps) {
  return createStore<ProjectState>()((set) => ({
    state: null,
    async refresh() {
      set({ state: await deps.getState() });
    },
    setState(s) {
      set({ state: s });
    },
    async run<T>(id: string, params: object = {}): Promise<RunResult<T>> {
      try {
        const value = (await deps.execute(id, params)) as T;
        set({ state: await deps.getState() });
        return { ok: true, value };
      } catch (e) {
        const error: CoreError = isCoreError(e)
          ? e
          : { code: 'unexpected', message: String((e as Error)?.message ?? e) };
        deps.notifyError(`errors.${error.code}`, error.message);
        return { ok: false, error };
      }
    },
  }));
}

export type ProjectStore = ReturnType<typeof createProjectStore>;

let appStore: ProjectStore | null = null;

export function projectStore(): ProjectStore {
  appStore ??= createProjectStore({
    execute: (id, params) => executeCommand(id, params),
    getState,
    notifyError: (key, detail) => pushToast({ kind: 'error', key, detail }),
  });
  return appStore;
}

export function useProject<T>(selector: (s: ProjectState) => T): T {
  return useStore(projectStore(), selector);
}
