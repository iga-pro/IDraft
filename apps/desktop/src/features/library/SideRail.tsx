import { CircuitBoard, Library } from 'lucide-react';
import { useTranslation } from 'react-i18next';

/** `schematic` shows the start screen while no project is open. */
export type MainView = 'schematic' | 'library';

const ITEMS: { view: MainView; icon: typeof Library }[] = [
  { view: 'schematic', icon: CircuitBoard },
  { view: 'library', icon: Library },
];

/** Narrow strip on the left that switches the main area. */
export function SideRail({ view, onChange }: { view: MainView; onChange(v: MainView): void }) {
  const { t } = useTranslation();
  return (
    <nav className="flex w-[72px] shrink-0 flex-col items-center gap-1 border-r border-line bg-surface py-2">
      {ITEMS.map(({ view: v, icon: Icon }) => {
        const current = v === view;
        return (
          <button
            key={v}
            type="button"
            data-testid={`rail-${v}`}
            aria-current={current ? 'page' : undefined}
            onClick={() => onChange(v)}
            className={`flex w-16 flex-col items-center gap-0.5 rounded-md py-1.5 text-[10px] leading-tight ${
              current
                ? 'bg-mask-soft font-medium text-mask'
                : 'text-ink-soft hover:bg-raised hover:text-ink'
            }`}
          >
            <Icon size={18} strokeWidth={1.75} />
            {t(`library.rail.${v}`)}
          </button>
        );
      })}
    </nav>
  );
}
