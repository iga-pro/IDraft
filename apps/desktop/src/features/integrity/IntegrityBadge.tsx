import { ShieldAlert, ShieldCheck, ShieldOff, ShieldQuestion } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { Verdict } from '../../lib/ipc';

export function IntegrityBadge({ verdict }: { verdict: Verdict | null }) {
  const { t } = useTranslation();
  if (!verdict) return null;
  const common = 'flex items-center gap-1';
  switch (verdict.status) {
    case 'verified':
      return (
        <span
          data-testid="integrity-badge"
          className={`${common} text-mask`}
          title={t('integrity.verifiedHint')}
        >
          <ShieldCheck size={13} />
          {t('integrity.verified')}
        </span>
      );
    case 'unofficial':
      return (
        <span
          data-testid="integrity-badge"
          className={common}
          title={t('integrity.unofficialHint')}
        >
          <ShieldOff size={13} />
          {t('integrity.unofficial')}
        </span>
      );
    case 'unchecked':
      return (
        <span
          data-testid="integrity-badge"
          className={`${common} text-ink-faint`}
          title={verdict.reason === 'pending' ? t('integrity.checking') : verdict.reason}
        >
          <ShieldQuestion size={13} />
          {verdict.reason === 'pending' ? t('integrity.checking') : t('integrity.unchecked')}
        </span>
      );
    default:
      return (
        <span data-testid="integrity-badge" className={`${common} font-medium text-danger`}>
          <ShieldAlert size={13} />
          {t('integrity.notGenuine')}
        </span>
      );
  }
}
