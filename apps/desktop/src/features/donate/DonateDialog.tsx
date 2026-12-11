import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { Check, Copy, Eye, Heart } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import { DONATIONS, type DonationId } from '../../config/official';
import { useCloseCountdown } from '../integrity/countdown';
import { CoinQr } from './CoinQr';

function DonationRow({
  id,
  address,
  shown,
  onToggle,
}: {
  id: DonationId;
  address: string;
  shown: boolean;
  onToggle(): void;
}) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  const coin = t(`donate.${id}`);

  const copy = async () => {
    await writeText(address);
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div className="flex gap-4 py-3.5" data-testid={`donate-${id}`}>
      <button
        type="button"
        data-testid={`donate-qr-${id}`}
        aria-pressed={shown}
        aria-label={t(shown ? 'donate.hideQr' : 'donate.showQr', { coin })}
        onClick={onToggle}
        className="group relative size-36 shrink-0 overflow-hidden rounded-xl border border-line bg-white p-1.5 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-mask"
      >
        <div
          className={`size-full transition-[filter,transform,opacity] duration-[400ms] ease-out motion-reduce:transition-none ${
            shown ? 'blur-0 scale-100 opacity-100' : 'scale-[1.04] opacity-75 blur-[5px]'
          }`}
        >
          <CoinQr id={id} address={address} />
        </div>
        <span
          className={`absolute inset-0 flex items-center justify-center transition-opacity duration-[400ms] ease-out motion-reduce:transition-none ${
            shown ? 'pointer-events-none opacity-0' : 'opacity-100'
          }`}
        >
          <span className="flex items-center gap-1 rounded-full bg-surface/90 px-2.5 py-1 text-xs font-medium text-ink shadow-sm group-hover:bg-surface">
            <Eye size={13} />
            {t('donate.show')}
          </span>
        </span>
      </button>
      <div className="min-w-0 flex-1">
        <div className="font-semibold text-ink">{coin}</div>
        <div className="text-xs text-ink-faint">{t(`donate.${id}Note`)}</div>
        <code className="mt-1.5 block rounded bg-raised px-2 py-1.5 font-mono text-xs break-all text-ink select-text">
          {address}
        </code>
        <Button
          size="sm"
          className="mt-2"
          onClick={copy}
          icon={copied ? <Check size={13} /> : <Copy size={13} />}
        >
          {copied ? t('donate.copied') : t('donate.copy')}
        </Button>
      </div>
    </div>
  );
}

/**
 * Donation addresses. With `closeDelayMs` it can be closed only that long
 * after it mounts (the request shown once after the first-run notice).
 */
export function DonateDialog({
  open,
  onClose,
  closeDelayMs = 0,
}: {
  open: boolean;
  onClose(): void;
  closeDelayMs?: number;
}) {
  const { t } = useTranslation();
  const left = useCloseCountdown(closeDelayMs);
  // One QR code at a time; all start hidden.
  const [shown, setShown] = useState<DonationId | null>(null);
  const canClose = left === 0;
  return (
    <Dialog
      open={open}
      onClose={canClose ? onClose : undefined}
      width="max-w-lg"
      testId="donate-dialog"
      title={
        <span className="flex items-center gap-2">
          <Heart size={16} className="text-danger" />
          {t('donate.title')}
        </span>
      }
      actions={
        <Button variant="primary" data-testid="donate-close" disabled={!canClose} onClick={onClose}>
          {canClose ? t('actions.close') : t('integrity.closeIn', { seconds: left })}
        </Button>
      }
    >
      <p>{t('donate.intro')}</p>
      <div className="mt-1 divide-y divide-line">
        {DONATIONS.map((d) => (
          <DonationRow
            key={d.id}
            {...d}
            shown={shown === d.id}
            onToggle={() => setShown((cur) => (cur === d.id ? null : d.id))}
          />
        ))}
      </div>
      <p className="mt-1 text-xs text-ink-faint">{t('donate.networkWarning')}</p>
    </Dialog>
  );
}
