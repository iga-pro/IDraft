import { createStore, useStore } from 'zustand';
import {
  executeCommand,
  isCoreError,
  type CoreError,
  type FootprintDetails,
  type ItemKind,
  type JobStarted,
  type JobStatus,
  type LibraryOverview,
  type ModelFetch,
  type ParsedQueryInfo,
  type SearchHit,
  type SearchRequest,
  type SearchResponse,
  type SymbolDetails,
} from '../lib/ipc';
import { pushToast } from './toasts';

export const SEARCH_DEBOUNCE_MS = 150;
export const POLL_MS = 400;
/** Hits fetched per page (the core allows up to 200). */
export const PAGE = 100;

export interface LibraryDeps {
  execute(id: string, params: object): Promise<unknown>;
  /** Shows an error to the person: translation key plus the core's detail message. */
  notifyError(key: string, detail: string): void;
  /** A job this store saw queued or running has finished (done or failed). */
  onJobFinished?(job: JobStatus): void;
}

export interface LibraryFilters {
  kind: ItemKind | null;
  library: string | null;
}

export interface LibraryDetails {
  symbol: SymbolDetails | null;
  footprint: FootprintDetails | null;
  loading: boolean;
}

export interface LibraryState {
  overview: LibraryOverview | null;
  query: string;
  filters: LibraryFilters;
  results: SearchHit[];
  total: number;
  parsed: ParsedQueryInfo | null;
  searching: boolean;
  /** Library names seen in the last search without a library filter. */
  libraries: string[];
  selected: SearchHit | null;
  details: LibraryDetails;
  /** Footprint whose 3D model is being downloaded. */
  fetching: string | null;

  refresh(): Promise<void>;
  /** Sets the query and searches after a short pause in typing. */
  search(query: string): void;
  setFilters(f: Partial<LibraryFilters>): Promise<void>;
  /** Searches the current query and filters now, from the first page. */
  runSearch(): Promise<void>;
  loadMore(): Promise<void>;
  select(hit: SearchHit | null): Promise<void>;
  install(version?: string): Promise<void>;
  addFolder(path: string): Promise<void>;
  refreshSource(sourceId?: number): Promise<void>;
  remove(sourceId: number): Promise<boolean>;
  fetchModel(footprintId: string): Promise<void>;
  /** Reloads the overview, and again every `POLL_MS` while a job is queued or running. */
  pollJobs(): Promise<void>;
}

const isActive = (j: JobStatus) => j.state === 'queued' || j.state === 'running';

const toError = (e: unknown): CoreError =>
  isCoreError(e) ? e : { code: 'unexpected', message: String((e as Error)?.message ?? e) };

/** `Library:Name` from a symbol's `Footprint` property, if it names one. */
function defaultFootprint(sym: SymbolDetails): string | null {
  const v = sym.symbol.properties.find((p) => p.key === 'Footprint')?.value.trim() ?? '';
  return /^[^:\s]+:[^:\s]+$/.test(v) ? v : null;
}

export function createLibraryStore(deps: LibraryDeps) {
  let debounce: ReturnType<typeof setTimeout> | null = null;
  let pollTimer: ReturnType<typeof setTimeout> | null = null;
  let polling = false;
  let searchSeq = 0;
  let selectSeq = 0;
  /** Jobs seen queued or running, so their end is announced once. */
  const watched = new Set<number>();

  return createStore<LibraryState>()((set, get) => {
    async function call<T>(id: string, params: object = {}): Promise<T | null> {
      try {
        return (await deps.execute(id, params)) as T;
      } catch (e) {
        const err = toError(e);
        deps.notifyError(`errors.${err.code}`, err.message);
        return null;
      }
    }

    function request(offset: number): SearchRequest {
      const { query, filters } = get();
      const r: SearchRequest = { query: query.trim() };
      if (filters.kind) r.kind = filters.kind;
      if (filters.library) r.library = filters.library;
      r.limit = PAGE;
      r.offset = offset;
      return r;
    }

    async function fetchPage(offset: number) {
      const req = request(offset);
      if (!req.query) {
        searchSeq++;
        set({ results: [], total: 0, parsed: null, searching: false });
        return;
      }
      const seq = ++searchSeq;
      set({ searching: true });
      let res: SearchResponse;
      try {
        res = (await deps.execute('library_search', req)) as SearchResponse;
      } catch (e) {
        if (seq !== searchSeq) return;
        const err = toError(e);
        set({ results: [], total: 0, parsed: null, searching: false });
        // No libraries yet: the view shows its empty state instead.
        if (err.code !== 'no_libraries') deps.notifyError(`errors.${err.code}`, err.message);
        return;
      }
      if (seq !== searchSeq) return;
      const results = offset === 0 ? res.hits : [...get().results, ...res.hits];
      const patch: Partial<LibraryState> = {
        results,
        total: res.total,
        parsed: res.query,
        searching: false,
      };
      if (!req.library && offset === 0) {
        patch.libraries = [...new Set(res.hits.map((h) => h.library))].sort();
      }
      set(patch);
    }

    async function loadDetails(hit: SearchHit) {
      const seq = ++selectSeq;
      set({ details: { symbol: null, footprint: null, loading: true } });
      const symbol = hit.symbol_id
        ? await call<SymbolDetails>('library_get_symbol', { id: hit.symbol_id })
        : null;
      const fpId = hit.footprint_id ?? (symbol ? defaultFootprint(symbol) : null);
      let footprint: FootprintDetails | null = null;
      if (fpId) {
        try {
          footprint = (await deps.execute('library_get_footprint', {
            id: fpId,
          })) as FootprintDetails;
        } catch (e) {
          // A symbol's default footprint may live in a library that is not installed.
          if (hit.footprint_id) {
            const err = toError(e);
            deps.notifyError(`errors.${err.code}`, err.message);
          }
        }
      }
      if (seq === selectSeq) set({ details: { symbol, footprint, loading: false } });
    }

    async function startJob(id: string, params: object = {}) {
      const started = await call<JobStarted>(id, params);
      if (started) watched.add(started.job_id);
      await get().pollJobs();
    }

    async function onJobsFinished(done: JobStatus[]) {
      for (const j of done) deps.onJobFinished?.(j);
      const fetching = get().fetching;
      if (fetching && done.some((j) => j.kind === 'fetch_model')) {
        set({ fetching: null });
        const fp = await call<FootprintDetails>('library_get_footprint', { id: fetching });
        const d = get().details;
        if (fp && d.footprint?.id === fp.id) set({ details: { ...d, footprint: fp } });
      }
      if (done.some((j) => j.kind !== 'fetch_model' && j.state === 'done')) {
        await get().runSearch();
      }
    }

    return {
      overview: null,
      query: '',
      filters: { kind: null, library: null },
      results: [],
      total: 0,
      parsed: null,
      searching: false,
      libraries: [],
      selected: null,
      details: { symbol: null, footprint: null, loading: false },
      fetching: null,

      async refresh() {
        await get().pollJobs();
      },

      search(query) {
        set({ query });
        if (debounce) clearTimeout(debounce);
        debounce = setTimeout(() => {
          debounce = null;
          void fetchPage(0);
        }, SEARCH_DEBOUNCE_MS);
      },

      async setFilters(f) {
        set({ filters: { ...get().filters, ...f } });
        await fetchPage(0);
      },

      async runSearch() {
        if (debounce) clearTimeout(debounce);
        debounce = null;
        await fetchPage(0);
      },

      async loadMore() {
        const { results, total, searching } = get();
        if (searching || results.length >= total) return;
        await fetchPage(results.length);
      },

      async select(hit) {
        set({ selected: hit });
        if (!hit) {
          selectSeq++;
          set({ details: { symbol: null, footprint: null, loading: false } });
          return;
        }
        await loadDetails(hit);
      },

      install: (version) => startJob('library_install_official', version ? { version } : {}),
      addFolder: (path) => startJob('library_add_folder', { path }),
      refreshSource: (sourceId) =>
        startJob('library_refresh', sourceId === undefined ? {} : { source_id: sourceId }),

      async remove(sourceId) {
        const ok = (await call('library_remove', { source_id: sourceId })) !== null;
        await get().pollJobs();
        if (ok) await get().runSearch();
        return ok;
      },

      async fetchModel(footprintId) {
        const res = await call<ModelFetch>('library_fetch_model', { footprint_id: footprintId });
        if (!res) return;
        if (res.job_id === null) {
          // Already on disk.
          const d = get().details;
          if (d.footprint?.id === footprintId && res.path) {
            set({
              details: {
                ...d,
                footprint: { ...d.footprint, model: { state: 'available', path: res.path } },
              },
            });
          }
          return;
        }
        watched.add(res.job_id);
        set({ fetching: footprintId });
        await get().pollJobs();
      },

      async pollJobs() {
        if (pollTimer) {
          clearTimeout(pollTimer);
          pollTimer = null;
        }
        if (polling) return;
        polling = true;
        let overview: LibraryOverview | null;
        try {
          overview = await call<LibraryOverview>('library_list');
        } finally {
          polling = false;
        }
        if (!overview) return;
        set({ overview });
        const finished: JobStatus[] = [];
        for (const j of overview.jobs) {
          if (isActive(j)) watched.add(j.id);
          else if (watched.delete(j.id)) finished.push(j);
        }
        if (overview.jobs.some(isActive)) {
          pollTimer = setTimeout(() => {
            pollTimer = null;
            void get().pollJobs();
          }, POLL_MS);
        }
        if (finished.length) await onJobsFinished(finished);
      },
    };
  });
}

export type LibraryStore = ReturnType<typeof createLibraryStore>;

let appStore: LibraryStore | null = null;

export function libraryStore(): LibraryStore {
  appStore ??= createLibraryStore({
    execute: (id, params) => executeCommand(id, params),
    notifyError: (key, detail) => pushToast({ kind: 'error', key, detail }),
    onJobFinished: (job) => {
      if (job.state === 'failed') {
        pushToast({ kind: 'error', key: 'library.jobFailed', detail: job.error ?? undefined });
      } else if (job.kind !== 'fetch_model') {
        pushToast({
          kind: 'info',
          key: 'library.jobDone',
          params: {
            symbols: job.symbols.toLocaleString(),
            footprints: job.footprints.toLocaleString(),
            skipped: String(job.skipped.length),
          },
        });
      }
    },
  });
  return appStore;
}

export function useLibrary<T>(selector: (s: LibraryState) => T): T {
  return useStore(libraryStore(), selector);
}
