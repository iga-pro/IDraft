import { Box, Download, PenTool } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { ExternalLink } from '../../components/ExternalLink';
import type { FootprintDetails, SearchHit, SymbolDetails, SymbolPin } from '../../lib/ipc';
import type { LibraryDetails } from '../../stores/library';
import { specOf, type PlaceSpec } from '../schematic/tools/place';
import { Preview } from './Preview';

/** Only web links open from a card: a library can put anything in `Datasheet`. */
export const isWebLink = (v: string | undefined | null): v is string =>
  !!v && /^https?:\/\/\S+$/i.test(v.trim());

const letter = (unit: number) => String.fromCharCode(64 + Math.min(Math.max(unit, 1), 26));

const byNumber = (a: SymbolPin, b: SymbolPin) =>
  a.number.localeCompare(b.number, undefined, { numeric: true });

/** Properties worth showing, under the names a person knows. */
function shownProperties(sym: SymbolDetails): [string, string][] {
  const out: [string, string][] = [];
  for (const p of sym.symbol.properties) {
    const v = p.value.trim();
    if (!v || v === '~' || p.key === 'Datasheet' || p.key === 'Description') continue;
    if (p.key === 'ki_keywords') out.push(['Keywords', v]);
    else if (!p.key.startsWith('ki_')) out.push([p.key, v]);
  }
  return out;
}

function Tile({ label, children, board }: { label: string; children: ReactNode; board?: boolean }) {
  return (
    <figure className="flex min-w-0 flex-col overflow-hidden rounded-lg border border-line">
      <div
        className={`relative flex h-72 items-center justify-center p-3 ${
          board ? 'bg-pv-board' : 'pcb-grid bg-pv-paper'
        }`}
      >
        {children}
      </div>
      <figcaption className="border-t border-line bg-surface px-3 py-1.5 text-xs font-medium text-ink-soft">
        {label}
      </figcaption>
    </figure>
  );
}

function ModelLine({
  fp,
  fetching,
  onFetch,
}: {
  fp: FootprintDetails;
  fetching: boolean;
  onFetch(): void;
}) {
  const { t } = useTranslation();
  const m = fp.model;
  if (m.state === 'downloadable') {
    return (
      <Button
        size="sm"
        data-testid="model-fetch"
        disabled={fetching}
        onClick={onFetch}
        icon={<Download size={14} />}
      >
        {fetching ? t('library.card.modelFetching') : t('library.card.modelFetch')}
      </Button>
    );
  }
  const text =
    m.state === 'available'
      ? t('library.card.modelAvailable', { path: m.path })
      : m.state === 'no_model'
        ? t('library.card.modelNone')
        : t('library.card.modelNotInLibrary');
  return (
    <span
      data-testid="model-state"
      className="flex min-w-0 items-center gap-1.5 text-xs text-ink-soft"
      title={text}
    >
      <Box size={14} className="shrink-0 text-ink-faint" />
      <span className="truncate">{text}</span>
    </span>
  );
}

/** The selected hit: its symbol and footprint side by side, then what a designer checks. */
export function ItemCard({
  hit,
  details,
  fetching,
  onFetchModel,
  onPlace,
}: {
  hit: SearchHit;
  details: LibraryDetails;
  fetching: string | null;
  onFetchModel(footprintId: string): void;
  /** Puts the part (with the hit's value and footprint) on the schematic. */
  onPlace?(spec: PlaceSpec): void;
}) {
  const { t } = useTranslation();
  const [viewIndex, setViewIndex] = useState(0);
  const { symbol, footprint, loading } = details;
  const views = symbol?.views ?? [];
  const current = views[Math.min(viewIndex, views.length - 1)];
  const multiUnit = new Set(views.map((v) => v.unit)).size > 1;

  const pins = current
    ? symbol!.symbol.units
        .filter(
          (u) =>
            (u.unit === 0 || u.unit === current.unit) &&
            (u.body_style === 0 || u.body_style === current.body_style),
        )
        .flatMap((u) => u.pins)
        .sort(byNumber)
    : [];
  const datasheet = symbol?.symbol.properties.find((p) => p.key === 'Datasheet')?.value;
  const description =
    hit.description ||
    symbol?.symbol.properties.find((p) => p.key === 'Description')?.value ||
    footprint?.footprint.description ||
    '';
  const mount = footprint?.footprint.attributes.includes('smd')
    ? t('library.card.smd')
    : footprint?.footprint.attributes.includes('through_hole')
      ? t('library.card.tht')
      : null;
  const spec = symbol ? specOf(hit, symbol.views) : null;
  const pending = (text: string) => (
    <span className="px-6 text-center text-xs text-ink-faint">{text}</span>
  );

  return (
    <article data-testid="item-card" className="mx-auto flex max-w-3xl flex-col gap-5 p-6">
      <header>
        <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
          <h2 data-testid="card-title" className="text-xl font-semibold tracking-tight text-ink">
            {hit.title}
          </h2>
          {hit.value && (
            <span
              data-testid="card-value"
              className="rounded bg-gold/15 px-2 py-0.5 text-sm font-semibold text-gold"
            >
              {hit.value}
            </span>
          )}
          <span className="text-xs text-ink-faint">{t(`library.kind.${hit.kind}`)}</span>
        </div>
        <p className="mt-1 font-mono text-xs text-ink-faint">
          {[hit.symbol_id, hit.footprint_id].filter(Boolean).join('  +  ')}
        </p>
        {description && <p className="mt-2 max-w-prose text-[13px] text-ink-soft">{description}</p>}
        {onPlace && spec && (
          <div className="mt-3">
            <Button
              size="sm"
              data-testid="card-place"
              icon={<PenTool size={14} />}
              onClick={() => onPlace(spec)}
            >
              {t('library.card.place')}
            </Button>
          </div>
        )}
      </header>

      <div className="grid grid-cols-2 gap-3">
        <Tile label={t('library.card.symbol')}>
          {current ? (
            <Preview
              view={current.view}
              kind="symbol"
              testId="preview-symbol"
              className="h-full w-full"
            />
          ) : (
            pending(loading ? t('library.card.loading') : t('library.card.noSymbol'))
          )}
          {views.length > 1 && (
            <div className="absolute top-2 left-2 flex flex-wrap gap-1">
              {views.map((v, i) => (
                <button
                  key={`${v.unit}-${v.body_style}`}
                  type="button"
                  data-testid="unit-tab"
                  aria-pressed={i === viewIndex}
                  onClick={() => setViewIndex(i)}
                  className={`rounded px-1.5 py-0.5 text-[11px] font-medium ${
                    i === viewIndex
                      ? 'bg-mask text-mask-ink'
                      : 'bg-surface/90 text-ink-soft hover:text-ink'
                  }`}
                >
                  {[
                    multiUnit || v.body_style === 1
                      ? t('library.card.unit', { unit: letter(v.unit) })
                      : null,
                    v.body_style > 1 ? t('library.card.alternate') : null,
                  ]
                    .filter(Boolean)
                    .join(', ')}
                </button>
              ))}
            </div>
          )}
        </Tile>
        <Tile label={t('library.card.footprint')} board>
          {footprint ? (
            <Preview
              view={footprint.view}
              kind="footprint"
              testId="preview-footprint"
              className="h-full w-full"
            />
          ) : (
            <span className="px-6 text-center text-xs text-pv-silk/70">
              {loading ? t('library.card.loading') : t('library.card.noFootprint')}
            </span>
          )}
        </Tile>
      </div>

      {(isWebLink(datasheet) || footprint) && (
        <div className="flex flex-wrap items-center gap-x-5 gap-y-2 text-[13px]">
          {isWebLink(datasheet) && (
            <ExternalLink href={datasheet.trim()} testId="card-datasheet">
              {t('library.card.datasheet')}
            </ExternalLink>
          )}
          {footprint && (
            <>
              <span data-testid="card-pads" className="text-ink-soft">
                {t('library.card.pads', { count: footprint.footprint.pads.length })}
                {mount && `, ${mount}`}
              </span>
              <ModelLine
                fp={footprint}
                fetching={fetching === footprint.id}
                onFetch={() => onFetchModel(footprint.id)}
              />
            </>
          )}
        </div>
      )}

      {symbol && (
        <div className="grid gap-6 md:grid-cols-2">
          <section>
            <h3 className="mb-2 text-[13px] font-semibold text-ink">
              {t('library.card.properties')}
            </h3>
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-[13px]">
              {shownProperties(symbol).map(([k, v]) => (
                <div key={k} className="contents">
                  <dt className="text-ink-faint">{k}</dt>
                  <dd className="min-w-0 break-words text-ink">{v}</dd>
                </div>
              ))}
            </dl>
          </section>
          {pins.length > 0 && (
            <section>
              <h3 className="mb-2 text-[13px] font-semibold text-ink">{t('library.card.pins')}</h3>
              <table className="w-full text-[13px]">
                <thead>
                  <tr className="text-left text-xs text-ink-faint">
                    <th className="w-12 pb-1 font-normal">{t('library.card.pinNumber')}</th>
                    <th className="pb-1 font-normal">{t('library.card.pinName')}</th>
                    <th className="pb-1 font-normal">{t('library.card.pinType')}</th>
                  </tr>
                </thead>
                <tbody>
                  {pins.map((p, i) => (
                    <tr
                      key={`${p.number}-${i}`}
                      data-testid="pin-row"
                      className="border-t border-line"
                    >
                      <td className="py-1 font-mono text-ink">{p.number}</td>
                      <td className="py-1 text-ink">{p.name === '~' ? '' : p.name}</td>
                      <td className="py-1 text-ink-soft">{p.electrical.replace(/_/g, ' ')}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </section>
          )}
        </div>
      )}
    </article>
  );
}
