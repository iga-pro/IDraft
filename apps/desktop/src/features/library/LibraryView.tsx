import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { Search } from 'lucide-react';
import { useCallback, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import type { ItemKind } from '../../lib/ipc';
import { libraryStore, useLibrary } from '../../stores/library';
import { EmptyLibraries } from './EmptyLibraries';
import { ItemCard } from './ItemCard';
import { JobProgress } from './JobProgress';
import { hitKey, ResultList } from './ResultList';

const KINDS: { kind: ItemKind | null; key: string }[] = [
  { kind: null, key: 'library.kindAll' },
  { kind: 'part', key: 'library.kindPart' },
  { kind: 'symbol', key: 'library.kindSymbol' },
  { kind: 'footprint', key: 'library.kindFootprint' },
];

const EXAMPLES = ['USB-C', 'LDO 3.3V', 'ESP32-C3'];

/** Asks for a folder with KiCad libraries and indexes it. */
export async function pickLibraryFolder() {
  const path = await openDialog({ directory: true, multiple: false });
  if (typeof path === 'string') await libraryStore().getState().addFolder(path);
}

export function LibraryView() {
  const { t } = useTranslation();
  const store = libraryStore();
  const overview = useLibrary((s) => s.overview);
  const query = useLibrary((s) => s.query);
  const filters = useLibrary((s) => s.filters);
  const results = useLibrary((s) => s.results);
  const total = useLibrary((s) => s.total);
  const searching = useLibrary((s) => s.searching);
  const libraries = useLibrary((s) => s.libraries);
  const selected = useLibrary((s) => s.selected);
  const details = useLibrary((s) => s.details);
  const fetching = useLibrary((s) => s.fetching);

  useEffect(() => {
    if (!store.getState().overview) void store.getState().refresh();
  }, [store]);

  // Keep a hit selected: the first one after a new search.
  useEffect(() => {
    const sel = store.getState().selected;
    if (results.length === 0) {
      if (sel) void store.getState().select(null);
      return;
    }
    if (!sel || !results.some((h) => hitKey(h) === hitKey(sel)))
      void store.getState().select(results[0]);
  }, [results, store]);

  const loadMore = useCallback(() => void store.getState().loadMore(), [store]);

  if (!overview) return <main className="flex-1" />;

  const jobs = overview.jobs;
  const busy = jobs.some((j) => j.state === 'queued' || j.state === 'running');

  if (overview.sources.length === 0) {
    return (
      <main className="flex min-h-0 flex-1 flex-col">
        <EmptyLibraries
          detected={overview.detected_kicad}
          busy={busy}
          onInstall={() => void store.getState().install()}
          onUseKicad={(path) => void store.getState().addFolder(path)}
          onAddFolder={() => void pickLibraryFolder()}
        />
        {busy && (
          <div className="flex justify-center border-t border-line bg-surface py-2 text-xs text-ink-soft">
            <JobProgress jobs={jobs} />
          </div>
        )}
      </main>
    );
  }

  const trimmed = query.trim();
  const runExample = (q: string) => {
    store.getState().search(q);
    void store.getState().runSearch();
  };

  return (
    <main className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas">
      <header className="flex flex-wrap items-center gap-2 border-b border-line bg-surface px-4 py-2.5">
        <label className="flex h-9 min-w-64 flex-1 items-center gap-2 rounded-md border border-line bg-canvas px-2.5 focus-within:border-mask">
          <Search size={16} className="shrink-0 text-ink-faint" />
          <input
            data-testid="library-search"
            autoFocus
            value={query}
            onChange={(e) => store.getState().search(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') void store.getState().runSearch();
            }}
            placeholder={t('library.searchPlaceholder')}
            aria-label={t('library.searchLabel')}
            className="min-w-0 flex-1 bg-transparent text-[14px] text-ink outline-none placeholder:text-ink-faint"
          />
        </label>
        <div className="inline-flex rounded-lg border border-line bg-raised p-0.5" role="group">
          {KINDS.map(({ kind, key }) => (
            <button
              key={key}
              type="button"
              data-testid={`kind-${kind ?? 'all'}`}
              aria-pressed={filters.kind === kind}
              onClick={() => void store.getState().setFilters({ kind })}
              className={`rounded-md px-2.5 py-1 text-[13px] ${
                filters.kind === kind
                  ? 'bg-surface font-medium text-ink shadow-sm'
                  : 'text-ink-soft hover:text-ink'
              }`}
            >
              {t(key)}
            </button>
          ))}
        </div>
        <select
          data-testid="library-filter"
          value={filters.library ?? ''}
          onChange={(e) => void store.getState().setFilters({ library: e.target.value || null })}
          className="h-9 max-w-48 rounded-md border border-line bg-surface px-2 text-[13px] text-ink"
          aria-label={t('library.allLibraries')}
        >
          <option value="">{t('library.allLibraries')}</option>
          {[...new Set([...libraries, ...(filters.library ? [filters.library] : [])])].map((l) => (
            <option key={l} value={l}>
              {l}
            </option>
          ))}
        </select>
      </header>

      {!trimmed ? (
        <section
          data-testid="library-start"
          className="pcb-grid flex flex-1 items-center justify-center p-8"
        >
          <div className="max-w-md rounded-xl border border-line bg-surface/90 p-6 backdrop-blur-sm">
            <h2 className="font-semibold">{t('library.startTitle')}</h2>
            <p className="mt-1.5 text-[13px] text-ink-soft">{t('library.startBody')}</p>
            <div className="mt-4 flex flex-wrap gap-2">
              {[t('library.example1'), ...EXAMPLES].map((q) => (
                <button
                  key={q}
                  type="button"
                  onClick={() => runExample(q)}
                  className="rounded-full border border-line bg-raised px-3 py-1 text-[13px] text-ink hover:border-mask hover:text-mask"
                >
                  {q}
                </button>
              ))}
            </div>
          </div>
        </section>
      ) : results.length === 0 && !searching ? (
        <section
          data-testid="library-nothing"
          className="flex flex-1 flex-col items-center justify-center p-8 text-center"
        >
          <p className="font-medium">{t('library.noResults', { query: trimmed })}</p>
          <p className="mt-1 text-[13px] text-ink-soft">{t('library.noResultsHint')}</p>
        </section>
      ) : (
        <div className="flex min-h-0 flex-1">
          <div className="flex w-80 shrink-0 flex-col border-r border-line bg-surface">
            <div className="border-b border-line px-3 py-1.5 text-xs text-ink-faint">
              {t('library.found', { count: total })}
            </div>
            <ResultList
              hits={results}
              total={total}
              selected={selected}
              onSelect={(h) => void store.getState().select(h)}
              onEndReached={loadMore}
            />
          </div>
          <div className="min-w-0 flex-1 overflow-y-auto">
            {selected ? (
              <ItemCard
                key={hitKey(selected)}
                hit={selected}
                details={details}
                fetching={fetching}
                onFetchModel={(id) => void store.getState().fetchModel(id)}
              />
            ) : (
              <p className="p-8 text-center text-[13px] text-ink-faint">
                {t('library.card.select')}
              </p>
            )}
          </div>
        </div>
      )}
    </main>
  );
}
