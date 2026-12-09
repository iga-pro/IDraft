import { X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useToasts } from '../stores/toasts';

export function Toaster() {
  const { t } = useTranslation();
  const toasts = useToasts((s) => s.toasts);
  const dismiss = useToasts((s) => s.dismiss);
  return (
    <div className="pointer-events-none fixed right-4 bottom-10 z-[60] flex w-80 flex-col gap-2">
      {toasts.map((toast) => (
        <div
          key={toast.id}
          role={toast.kind === 'error' ? 'alert' : 'status'}
          className={`pointer-events-auto flex gap-3 rounded-lg border bg-surface px-3.5 py-3 shadow-lg ${
            toast.kind === 'error' ? 'border-danger/50' : 'border-line'
          }`}
        >
          <div className="min-w-0 flex-1">
            <div className={toast.kind === 'error' ? 'font-medium text-danger' : 'text-ink'}>
              {t(toast.key, toast.params ?? {})}
            </div>
            {toast.detail && (
              <div
                className="mt-0.5 truncate font-mono text-xs text-ink-faint"
                title={toast.detail}
              >
                {toast.detail}
              </div>
            )}
          </div>
          <button
            type="button"
            aria-label={t('actions.dismiss')}
            className="text-ink-faint hover:text-ink"
            onClick={() => dismiss(toast.id)}
          >
            <X size={15} />
          </button>
        </div>
      ))}
    </div>
  );
}
