import { LoaderCircle } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import type { Origin } from '../../lib/ipc';

/** Shown while an agent holds a transaction: the person can roll it back. */
export function BusyBanner({ owner, abort }: { owner: Origin | null; abort(): Promise<void> }) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  if (owner?.kind !== 'agent') return null;

  const onAbort = async () => {
    setBusy(true);
    try {
      await abort();
    } catch {
      // The agent finished its step meanwhile: nothing to abort.
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      data-testid="busy-banner"
      role="status"
      className="fixed left-1/2 top-14 z-40 flex -translate-x-1/2 items-center gap-3 rounded-lg border border-gold/60 bg-surface py-2 pl-3.5 pr-2 shadow-lg"
    >
      <LoaderCircle size={15} className="text-gold motion-safe:animate-spin" aria-hidden />
      <span className="text-[13px] text-ink">{t('agent.busy', { client: owner.session })}</span>
      <Button size="sm" variant="secondary" disabled={busy} onClick={onAbort}>
        {t('agent.abort')}
      </Button>
    </div>
  );
}
