import { openUrl } from '@tauri-apps/plugin-opener';
import { Download, LoaderCircle, X } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { updateInstall, type UpdateInfo } from '../../lib/ipc';

export function UpdateBanner({ info, onDismiss }: { info: UpdateInfo; onDismiss(): void }) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const install = async () => {
    setBusy(true);
    setError(null);
    try {
      await updateInstall(); // restarts the app on success
    } catch (e) {
      setError(typeof e === 'string' ? e : 'download_failed');
      setBusy(false);
    }
  };

  return (
    <div
      data-testid="update-banner"
      className="fixed bottom-10 left-4 z-40 w-80 rounded-lg border border-line bg-surface p-3.5 shadow-lg"
    >
      <div className="flex items-start gap-2.5">
        <Download size={16} className="mt-0.5 shrink-0 text-mask" />
        <div className="min-w-0 flex-1">
          <div className="font-medium text-ink">
            {t('update.available', { version: info.version })}
          </div>
          <div className="text-xs text-ink-soft">
            {info.can_auto_install ? t('update.verifiedNote') : t('update.manualNote')}
          </div>
          {error && <div className="mt-1.5 text-xs text-danger">{t(`update.errors.${error}`)}</div>}
        </div>
        <button
          type="button"
          aria-label={t('update.later')}
          onClick={onDismiss}
          className="text-ink-faint hover:text-ink"
        >
          <X size={15} />
        </button>
      </div>
      <div className="mt-3 flex justify-end gap-2">
        <Button size="sm" variant="ghost" onClick={onDismiss}>
          {t('update.later')}
        </Button>
        {info.can_auto_install ? (
          <Button
            size="sm"
            variant="primary"
            disabled={busy}
            onClick={install}
            icon={busy ? <LoaderCircle size={13} className="animate-spin" /> : undefined}
          >
            {busy ? t('update.installing') : t('update.install')}
          </Button>
        ) : (
          <Button size="sm" variant="primary" onClick={() => void openUrl(info.release_url)}>
            {t('update.openRelease')}
          </Button>
        )}
      </div>
    </div>
  );
}
