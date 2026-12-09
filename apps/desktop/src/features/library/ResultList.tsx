import { Component, Cpu, Grid2x2 } from 'lucide-react';
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { ItemKind, SearchHit } from '../../lib/ipc';

export const ROW_HEIGHT = 44;
const OVERSCAN = 8;
/** Height used before the list is laid out (and in tests). */
const FALLBACK_HEIGHT = 720;
/** Ask for the next page this many rows before the end. */
const PREFETCH_ROWS = 10;

const ICON: Record<ItemKind, typeof Cpu> = { part: Cpu, symbol: Component, footprint: Grid2x2 };

export const hitKey = (h: SearchHit) =>
  `${h.kind}|${h.symbol_id ?? ''}|${h.footprint_id ?? ''}|${h.value ?? ''}`;

const nameOf = (id: string | null) => (id ? id.slice(id.indexOf(':') + 1) : null);

/** A long list of search hits; only the rows in view are in the page. */
export function ResultList({
  hits,
  total,
  selected,
  onSelect,
  onEndReached,
}: {
  hits: SearchHit[];
  total: number;
  selected: SearchHit | null;
  onSelect(hit: SearchHit): void;
  onEndReached(): void;
}) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [height, setHeight] = useState(FALLBACK_HEIGHT);

  useEffect(() => {
    const el = ref.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => setHeight(el.clientHeight || FALLBACK_HEIGHT));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const first = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const last = Math.min(hits.length, Math.ceil((scrollTop + height) / ROW_HEIGHT) + OVERSCAN);

  useEffect(() => {
    if (hits.length < total && last >= hits.length - PREFETCH_ROWS) onEndReached();
  }, [last, hits.length, total, onEndReached]);

  const selectedKey = selected ? hitKey(selected) : null;

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const cur = hits.findIndex((h) => hitKey(h) === selectedKey);
    const next = Math.min(hits.length - 1, Math.max(0, cur + (e.key === 'ArrowDown' ? 1 : -1)));
    if (next < 0 || next === cur) return;
    onSelect(hits[next]);
    const el = ref.current;
    if (!el) return;
    const top = next * ROW_HEIGHT;
    if (top < el.scrollTop) el.scrollTop = top;
    else if (top + ROW_HEIGHT > el.scrollTop + el.clientHeight)
      el.scrollTop = top + ROW_HEIGHT - el.clientHeight;
  };

  return (
    <div
      ref={ref}
      data-testid="result-list"
      role="listbox"
      tabIndex={0}
      aria-label={t('library.searchLabel')}
      onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
      onKeyDown={onKeyDown}
      className="relative min-h-0 flex-1 overflow-y-auto focus-visible:outline-offset-[-2px]"
    >
      <div style={{ height: hits.length * ROW_HEIGHT }} className="relative">
        {hits.slice(first, last).map((hit, k) => {
          const i = first + k;
          const key = hitKey(hit);
          const active = key === selectedKey;
          const Icon = ICON[hit.kind];
          const fp = nameOf(hit.footprint_id);
          return (
            <button
              key={`${i}:${key}`}
              type="button"
              role="option"
              aria-selected={active}
              data-testid="result-row"
              onClick={() => onSelect(hit)}
              tabIndex={-1}
              style={{ top: i * ROW_HEIGHT, height: ROW_HEIGHT }}
              className={`absolute inset-x-0 flex items-center gap-2.5 border-l-2 px-3 text-left ${
                active ? 'border-gold bg-mask-soft' : 'border-transparent hover:bg-raised'
              }`}
            >
              <Icon
                size={15}
                strokeWidth={1.75}
                className={`shrink-0 ${hit.kind === 'part' ? 'text-mask' : 'text-ink-faint'}`}
                aria-label={t(`library.kind.${hit.kind}`)}
              />
              <span className="min-w-0 flex-1">
                <span className="flex items-baseline gap-2">
                  <span
                    data-testid="result-title"
                    className="truncate text-[13px] font-medium text-ink"
                  >
                    {hit.title}
                  </span>
                  {hit.value && (
                    <span className="shrink-0 rounded bg-gold/15 px-1.5 text-[11px] font-semibold text-gold">
                      {hit.value}
                    </span>
                  )}
                </span>
                <span className="block truncate text-[11px] text-ink-faint">
                  {hit.kind === 'part' && fp ? (
                    <span className="font-mono">{fp}</span>
                  ) : (
                    <>
                      <span className="text-ink-soft">{hit.library}</span>
                      {hit.description && <span> {hit.description}</span>}
                    </>
                  )}
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
