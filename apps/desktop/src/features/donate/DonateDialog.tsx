import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { Check, Copy, Heart } from 'lucide-react';
import QRCode from 'qrcode';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import { DONATIONS, type DonationId } from '../../config/official';
import { useCloseCountdown } from '../integrity/countdown';

function DonationRow({ id, address }: { id: DonationId; address: string }) {
  const { t } = useTranslation();
  const [qr, setQr] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    // Generated locally: no request leaves the computer.
    QRCode.toDataURL(address, { margin: 1, width: 192, errorCorrectionLevel: 'M' }).then(setQr);
  }, [address]);

  const copy = async () => {
    await writeText(address);
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div className="flex gap-4 py-3.5" data-testid={`donate-${id}`}>
      <div className="size-24 shrink-0 rounded-md border border-line bg-white p-1">
        {qr && (
          <img src={qr} alt={t(`donate.${id}`)} className="size-full [image-rendering:pixelated]" />
        )}
      </div>
      <div className="min-w-0 flex-1">
        <div className="font-semibold text-ink">{t(`donate.${id}`)}</div>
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
          <DonationRow key={d.id} {...d} />
        ))}
      </div>
      <p className="mt-1 text-xs text-ink-faint">{t('donate.networkWarning')}</p>
    </Dialog>
  );
}
