import { useEffect, useRef, type ReactNode } from 'react';

export interface DialogProps {
  open: boolean;
  title: ReactNode;
  /** Called on Escape / backdrop click. Omit to make the dialog non-dismissable. */
  onClose?: () => void;
  children: ReactNode;
  actions?: ReactNode;
  tone?: 'default' | 'danger';
  width?: string;
  testId?: string;
}

export function Dialog({
  open,
  title,
  onClose,
  children,
  actions,
  tone = 'default',
  width = 'max-w-md',
  testId,
}: DialogProps) {
  const panel = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    panel.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && onClose) {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [open, onClose]);

  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-6 backdrop-blur-[2px]"
      onMouseDown={(e) => e.target === e.currentTarget && onClose?.()}
    >
      <div
        ref={panel}
        role="dialog"
        aria-modal="true"
        tabIndex={-1}
        data-testid={testId}
        className={`flex max-h-[calc(100vh-3rem)] w-full ${width} flex-col overflow-hidden rounded-xl border bg-surface shadow-2xl outline-none ${
          tone === 'danger' ? 'border-danger' : 'border-line'
        }`}
      >
        <div
          className={`shrink-0 border-b px-5 py-3.5 text-[15px] font-semibold ${
            tone === 'danger' ? 'border-danger/40 bg-danger-soft text-danger' : 'border-line'
          }`}
        >
          {title}
        </div>
        <div className="min-h-0 overflow-y-auto px-5 py-4 text-ink-soft">{children}</div>
        {actions && (
          <div className="flex shrink-0 justify-end gap-2 border-t border-line bg-raised px-5 py-3">
            {actions}
          </div>
        )}
      </div>
    </div>
  );
}
