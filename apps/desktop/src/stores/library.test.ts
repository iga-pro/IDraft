import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { JobStatus, LibraryOverview, SearchHit, SearchRequest } from '../lib/ipc';
import { createLibraryStore, PAGE, POLL_MS, SEARCH_DEBOUNCE_MS, type LibraryDeps } from './library';

const hit = (i: number): SearchHit => ({
  kind: 'footprint',
  symbol_id: null,
  footprint_id: `Lib:F${i}`,
  value: null,
  title: `F${i}`,
  description: '',
  library: i % 2 ? 'Odd' : 'Even',
  package: null,
  params: [],
});

const job = (state: JobStatus['state'], over: Partial<JobStatus> = {}): JobStatus => ({
  id: 7,
  kind: 'install_official',
  state,
  progress: state === 'done' ? 1 : 0.5,
  message: null,
  symbols: 0,
  footprints: 0,
  skipped: [],
  error: null,
  ...over,
});

const overview = (jobs: JobStatus[] = []): LibraryOverview => ({
  sources: [],
  jobs,
  detected_kicad: [],
  models_dir: '/data/models',
});

function deps(handlers: Record<string, (p: never) => unknown>): LibraryDeps & {
  calls: [string, object][];
} {
  const calls: [string, object][] = [];
  return {
    calls,
    execute: vi.fn(async (id: string, params: object) => {
      calls.push([id, params]);
      const h = handlers[id];
      if (!h) throw { code: 'unknown_command', message: id };
      return h(params as never);
    }),
    notifyError: vi.fn(),
    onJobFinished: vi.fn(),
  };
}

const searches = (d: { calls: [string, object][] }) =>
  d.calls.filter(([id]) => id === 'library_search').map(([, p]) => p as SearchRequest);

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

describe('library store', () => {
  it('store_searches_and_pages', async () => {
    const TOTAL = 250;
    const d = deps({
      library_search: (p: SearchRequest) => {
        const from = p.offset ?? 0;
        const n = Math.max(0, Math.min(p.limit ?? 20, TOTAL - from));
        return {
          hits: Array.from({ length: n }, (_, k) => hit(from + k)),
          total: TOTAL,
          query: { category: null, value: null, package: null, text: [p.query] },
        };
      },
    });
    const store = createLibraryStore(d);

    // Debounced: only the last query within the window is sent.
    store.getState().search('r');
    store.getState().search('re');
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS - 1);
    expect(searches(d)).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(1);
    expect(searches(d)).toEqual([{ query: 're', limit: PAGE, offset: 0 }]);
    expect(store.getState().results).toHaveLength(PAGE);
    expect(store.getState().total).toBe(TOTAL);
    expect(store.getState().libraries).toEqual(['Even', 'Odd']);

    await store.getState().loadMore();
    await store.getState().loadMore();
    expect(store.getState().results).toHaveLength(TOTAL);
    expect(store.getState().results[TOTAL - 1].title).toBe(`F${TOTAL - 1}`);
    await store.getState().loadMore();
    expect(searches(d)).toHaveLength(3);
    expect(searches(d)[2]).toEqual({ query: 're', limit: PAGE, offset: 2 * PAGE });

    // Filters apply at once and start from the first page.
    await store.getState().setFilters({ kind: 'footprint', library: 'Odd' });
    expect(searches(d).at(-1)).toEqual({
      query: 're',
      kind: 'footprint',
      library: 'Odd',
      limit: PAGE,
      offset: 0,
    });
    // Library choices stay those of the unfiltered search.
    expect(store.getState().libraries).toEqual(['Even', 'Odd']);

    // An empty query clears the list without asking the core.
    const before = searches(d).length;
    store.getState().search('  ');
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    expect(searches(d)).toHaveLength(before);
    expect(store.getState().results).toEqual([]);
    expect(store.getState().total).toBe(0);
  });

  it('ignores a stale answer that arrives after a newer query', async () => {
    let release: (v: unknown) => void = () => {};
    const d = deps({
      library_search: (p: SearchRequest) =>
        p.query === 'slow'
          ? new Promise((r) => (release = r))
          : {
              hits: [hit(1)],
              total: 1,
              query: { category: null, value: null, package: null, text: [] },
            },
    });
    const store = createLibraryStore(d);
    store.getState().search('slow');
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    store.getState().search('fast');
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    release({
      hits: [hit(2), hit(3)],
      total: 2,
      query: { category: null, value: null, package: null, text: [] },
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().results.map((h) => h.title)).toEqual(['F1']);
  });

  it('treats no_libraries as an empty result, not an error', async () => {
    const d = deps({
      library_search: () => {
        throw { code: 'no_libraries', message: 'no libraries yet' };
      },
    });
    const store = createLibraryStore(d);
    store.getState().search('r');
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    expect(store.getState().results).toEqual([]);
    expect(d.notifyError).not.toHaveBeenCalled();
  });

  it('store_polls_jobs_until_done', async () => {
    const states: JobStatus[][] = [
      [job('queued')],
      [job('running')],
      [job('done', { symbols: 22911, footprints: 15468 })],
    ];
    let n = 0;
    const d = deps({
      library_install_official: () => ({ job_id: 7 }),
      library_list: () => overview(states[Math.min(n++, states.length - 1)]),
      library_search: () => ({
        hits: [hit(1)],
        total: 1,
        query: { category: null, value: null, package: null, text: [] },
      }),
    });
    const store = createLibraryStore(d);
    store.setState({ query: 'r' });

    await store.getState().install();
    expect(d.calls[0]).toEqual(['library_install_official', {}]);
    const lists = () => d.calls.filter(([id]) => id === 'library_list').length;
    expect(lists()).toBe(1);
    expect(store.getState().overview?.jobs[0].state).toBe('queued');

    await vi.advanceTimersByTimeAsync(POLL_MS);
    expect(lists()).toBe(2);
    await vi.advanceTimersByTimeAsync(POLL_MS);
    expect(lists()).toBe(3);
    expect(d.onJobFinished).toHaveBeenCalledTimes(1);
    expect(d.onJobFinished).toHaveBeenCalledWith(
      expect.objectContaining({ id: 7, state: 'done', symbols: 22911 }),
    );
    // The finished job re-runs the current search.
    expect(searches(d)).toEqual([{ query: 'r', limit: PAGE, offset: 0 }]);

    // Nothing is running any more: polling stops.
    await vi.advanceTimersByTimeAsync(POLL_MS * 5);
    expect(lists()).toBe(3);
    // A job already finished before the store saw it run is not announced.
    expect(d.onJobFinished).toHaveBeenCalledTimes(1);
  });

  it('runs one poll loop even when asked twice', async () => {
    const d = deps({ library_list: () => overview([job('running')]) });
    const store = createLibraryStore(d);
    await Promise.all([store.getState().pollJobs(), store.getState().pollJobs()]);
    await vi.advanceTimersByTimeAsync(POLL_MS);
    const lists = d.calls.filter(([id]) => id === 'library_list').length;
    expect(lists).toBeLessThanOrEqual(3);
    await vi.advanceTimersByTimeAsync(POLL_MS);
    expect(d.calls.filter(([id]) => id === 'library_list').length).toBe(lists + 1);
  });

  it('select loads the symbol and its default footprint', async () => {
    const d = deps({
      library_get_symbol: (p: { id: string }) => ({
        id: p.id,
        library: 'Device',
        symbol: {
          name: 'R',
          extends: null,
          power: false,
          units: [],
          properties: [{ key: 'Footprint', value: 'Resistor_SMD:R_0603', at: null, hidden: true }],
        },
        views: [],
      }),
      library_get_footprint: (p: { id: string }) => ({ id: p.id }),
    });
    const store = createLibraryStore(d);
    await store
      .getState()
      .select({ ...hit(1), kind: 'symbol', symbol_id: 'Device:R', footprint_id: null });
    expect(store.getState().details.symbol?.id).toBe('Device:R');
    expect(store.getState().details.footprint?.id).toBe('Resistor_SMD:R_0603');
  });

  it('fetchModel follows the download job and reloads the footprint', async () => {
    let n = 0;
    const d = deps({
      library_fetch_model: () => ({ path: null, job_id: 9 }),
      library_list: () =>
        overview([job(n++ === 0 ? 'running' : 'done', { id: 9, kind: 'fetch_model' })]),
      library_get_footprint: (p: { id: string }) => ({
        id: p.id,
        model: n >= 2 ? { state: 'available', path: '/m.step' } : { state: 'downloadable' },
      }),
    });
    const store = createLibraryStore(d);
    await store.getState().select({ ...hit(1), footprint_id: 'Lib:F1' });
    expect(store.getState().details.footprint?.model.state).toBe('downloadable');
    await store.getState().fetchModel('Lib:F1');
    expect(store.getState().fetching).toBe('Lib:F1');
    await vi.advanceTimersByTimeAsync(POLL_MS);
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().fetching).toBe(null);
    expect(store.getState().details.footprint?.model).toEqual({
      state: 'available',
      path: '/m.step',
    });
  });
});
