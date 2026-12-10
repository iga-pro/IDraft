import { FileText } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { SheetInfo } from '../../lib/ipc';

/** The sheet a double-clicked object opens: a sheet box opens its child. */
export function childSheetOf(got: unknown): string | null {
  const g = got as { type?: string; entity?: { child?: unknown } } | null;
  return g?.type === 'sheet_symbol' && typeof g.entity?.child === 'string' ? g.entity.child : null;
}

/** The parent of a sheet; `null` for the root (or an unknown sheet). */
export function parentOf(sheets: SheetInfo[], sheet: string | null): string | null {
  return sheets.find((s) => s.id === sheet)?.parent ?? null;
}

/** Sheets in tree order: each parent, then its children by page. */
export function treeOrder(sheets: SheetInfo[]): SheetInfo[] {
  const byParent = new Map<string | null, SheetInfo[]>();
  for (const s of sheets) {
    const list = byParent.get(s.parent) ?? [];
    list.push(s);
    byParent.set(s.parent, list);
  }
  const out: SheetInfo[] = [];
  const walk = (parent: string | null) => {
    for (const s of (byParent.get(parent) ?? []).sort((a, b) => a.page - b.page)) {
      out.push(s);
      walk(s.id);
    }
  };
  walk(null);
  return out;
}

/**
 * The project's sheets as a tree. Double-click (or Enter) opens a sheet;
 * Backspace goes to the parent of the shown one.
 */
export function SheetTree({
  sheets,
  current,
  onOpen,
}: {
  sheets: SheetInfo[];
  current: string | null;
  onOpen(sheet: string): void;
}) {
  const { t } = useTranslation();
  const parent = parentOf(sheets, current);
  return (
    <section className="flex flex-col gap-1.5">
      <h2 className="text-[13px] font-semibold text-ink">{t('schematic.sheets.title')}</h2>
      <ul
        role="tree"
        tabIndex={0}
        aria-label={t('schematic.sheets.title')}
        title={t('schematic.sheets.hint')}
        className="flex flex-col rounded-md outline-none focus-visible:ring-2 focus-visible:ring-mask/40"
        onKeyDown={(e) => {
          if (e.key === 'Backspace' && parent) {
            e.preventDefault();
            onOpen(parent);
          }
        }}
      >
        {treeOrder(sheets).map((s) => (
          <li
            key={s.id}
            role="treeitem"
            aria-selected={s.id === current}
            aria-level={s.depth + 1}
            tabIndex={-1}
            onDoubleClick={() => onOpen(s.id)}
            onKeyDown={(e) => e.key === 'Enter' && onOpen(s.id)}
            style={{ paddingLeft: `${0.5 + s.depth * 0.9}rem` }}
            className={`flex cursor-default items-center gap-1.5 rounded-md py-1 pr-2 text-[13px] ${
              s.id === current ? 'bg-raised font-medium text-ink' : 'text-ink-soft hover:bg-raised'
            }`}
          >
            <FileText size={13} aria-hidden className="shrink-0 opacity-70" />
            <span className="truncate">{s.name}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}
