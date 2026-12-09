import { CircleHelp } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { IconButton } from './Button';

export type HelpItem = 'about' | 'donate' | 'sources';

export function HelpMenu({ onSelect }: { onSelect(item: HelpItem): void }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener('mousedown', close);
    return () => window.removeEventListener('mousedown', close);
  }, [open]);

  const items: HelpItem[] = ['sources', 'donate', 'about'];
  return (
    <div ref={root} className="relative">
      <IconButton
        data-testid="help-open"
        label={t('help.menu')}
        icon={<CircleHelp size={17} />}
        onClick={() => setOpen((o) => !o)}
      />
      {open && (
        <div
          role="menu"
          className="absolute top-9 right-0 z-40 w-56 rounded-lg border border-line bg-surface py-1 shadow-lg"
        >
          {items.map((item) => (
            <button
              key={item}
              type="button"
              role="menuitem"
              data-testid={`help-${item}`}
              onClick={() => {
                setOpen(false);
                onSelect(item);
              }}
              className="block w-full px-3.5 py-2 text-left text-[13px] text-ink hover:bg-raised"
            >
              {t(`help.${item}`)}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
