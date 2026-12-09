import { ShieldCheck } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import { ExternalLink } from '../../components/ExternalLink';
import { OFFICIAL_SOURCES } from '../../config/official';

export function OfficialSourcesList() {
  return (
    <ul className="space-y-1.5">
      {OFFICIAL_SOURCES.map((s) => (
        <li key={s.url} className="flex items-center gap-2">
          <ShieldCheck size={15} className="shrink-0 text-mask" />
          <ExternalLink href={s.url}>{s.label}</ExternalLink>
        </li>
      ))}
    </ul>
  );
}

/** Shown on first launch (and from Help) — where to get genuine IDraft. */
export function FirstRunDialog({ open, onAcknowledge }: { open: boolean; onAcknowledge(): void }) {
  const { t } = useTranslation();
  return (
    <Dialog
      open={open}
      title={t('firstRun.title')}
      testId="first-run"
      actions={
        <Button variant="primary" data-testid="first-run-ack" onClick={onAcknowledge}>
          {t('firstRun.ack')}
        </Button>
      }
    >
      <p>{t('firstRun.body')}</p>
      <div className="my-3.5 rounded-lg border border-line bg-raised px-3.5 py-3">
        <OfficialSourcesList />
      </div>
      <p className="text-[13px]">{t('firstRun.warning')}</p>
    </Dialog>
  );
}
