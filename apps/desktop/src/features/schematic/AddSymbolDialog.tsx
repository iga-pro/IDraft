import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Dialog } from '../../components/Dialog';
import { executeCommand, type SearchHit, type SearchResponse } from '../../lib/ipc';
import { specOf, type PlaceSpec } from './tools/place';

type Execute = (id: string, params: object) => Promise<unknown>;

/** Waits this long after the last key before searching. */
const DEBOUNCE_MS = 150;

/** Finds a part in the libraries (A on the canvas) and hands it to the place tool. */
export function AddSymbolDialog({
  open,
  onClose,
  onPick,
  execute = executeCommand,
}: {
  open: boolean;
  onClose(): void;
  onPick(spec: PlaceSpec): void;
  execute?: Execute;
}) {
  const { t } = useTranslation();
  const [query, setQuery] = useState('');
  const [hits, setHits] = useState<SearchHit[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !query.trim()) return;
    let live = true;
    const timer = setTimeout(() => {
      execute('library_search', { query: query.trim(), limit: 30 })
        .then((r) => {
          if (!live) return;
          setHits((r as SearchResponse).hits);
          setError(null);
        })
        .catch((e: unknown) => live && setError(String((e as { message?: string }).message ?? e)));
    }, DEBOUNCE_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [open, query, execute]);

  // An empty search shows nothing, whatever the last search found.
  const shown = query.trim() ? hits : null;

  const pick = async (hit: SearchHit) => {
    const sym = (await execute('library_get_symbol', { id: hit.symbol_id })) as {
      views: { unit: number }[];
    };
    const spec = specOf(hit, sym.views);
    if (spec) onPick(spec);
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={t('schematic.add.title')}
      width="max-w-xl"
      testId="add-symbol"
    >
      <input
        type="search"
        autoFocus
        value={query}
        placeholder={t('schematic.add.placeholder')}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={(e) => {
          const first = shown?.find((h) => h.symbol_id);
          if (e.key === 'Enter' && first) void pick(first);
        }}
        className="w-full rounded-md border border-line bg-raised px-3 py-2 text-[13px] text-ink outline-none focus:border-mask"
      />
      {error && <p className="mt-3 text-xs text-danger">{error}</p>}
      {shown && shown.length === 0 && <p className="mt-3 text-xs">{t('schematic.add.empty')}</p>}
      {shown && shown.length > 0 && (
        <ul className="mt-3 max-h-80 overflow-y-auto">
          {shown.map((h) => (
            <li key={`${h.symbol_id}|${h.footprint_id}|${h.value}`}>
              <button
                type="button"
                disabled={!h.symbol_id}
                title={h.symbol_id ? undefined : t('schematic.add.noSymbol')}
                onClick={() => void pick(h)}
                className="flex w-full flex-col items-start rounded-md px-2 py-1.5 text-left hover:bg-raised disabled:opacity-50 disabled:hover:bg-transparent"
              >
                <span className="text-[13px] text-ink">{h.title}</span>
                <span className="font-mono text-[11px] text-ink-faint">
                  {[h.symbol_id, h.footprint_id].filter(Boolean).join('  +  ')}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </Dialog>
  );
}
