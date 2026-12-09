import { ShieldAlert } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import { OfficialSourcesList } from '../firstRun/FirstRunDialog';
import { CLOSE_DELAY_MS, closeCountdown } from './countdown';

/**
 * Red warning shown on every launch while the app's files do not match the
 * official release. It can be closed only 7 seconds after it appears: render
 * it only while it should be visible, so the countdown starts on mount.
 */
export function IntegrityWarning({ onClose }: { onClose(): void }) {
  const { t } = useTranslation();
  const [openedAt] = useState(() => Date.now());
  const [left, setLeft] = useState(() => closeCountdown(openedAt, Date.now()));

  useEffect(() => {
    const timer = setInterval(() => {
      const l = closeCountdown(openedAt, Date.now());
      setLeft(l);
      if (l === 0) clearInterval(timer);
    }, 200);
    const done = setTimeout(() => setLeft(0), CLOSE_DELAY_MS);
    return () => {
      clearInterval(timer);
      clearTimeout(done);
    };
  }, [openedAt]);

  const canClose = left === 0;
  return (
    <Dialog
      open
      tone="danger"
      testId="integrity-warning"
      onClose={canClose ? onClose : undefined}
      title={
        <span className="flex items-center gap-2">
          <ShieldAlert size={18} />
          {t('integrity.title')}
        </span>
      }
      actions={
        <Button data-testid="integrity-close" disabled={!canClose} onClick={onClose}>
          {canClose ? t('actions.close') : t('integrity.closeIn', { seconds: left })}
        </Button>
      }
    >
      <p className="font-medium text-ink">{t('integrity.body')}</p>
      <p className="mt-2">{t('integrity.advice')}</p>
      <div className="my-3.5 rounded-lg border border-line bg-raised px-3.5 py-3">
        <OfficialSourcesList />
      </div>
    </Dialog>
  );
}
