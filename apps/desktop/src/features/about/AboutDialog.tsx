import { Heart } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import { ExternalLink } from '../../components/ExternalLink';
import { HOMEPAGE, LICENSE_URL, OFFICIAL_SOURCES, PUBLISHER } from '../../config/official';
import type { AppInfo } from '../../lib/ipc';

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex gap-3 py-1.5">
      <dt className="w-32 shrink-0 text-ink-faint">{label}</dt>
      <dd className="min-w-0 text-ink">{children}</dd>
    </div>
  );
}

export function AboutDialog(props: {
  open: boolean;
  onClose(): void;
  info: AppInfo | null;
  onDonate(): void;
}) {
  const { t } = useTranslation();
  const info = props.info;
  return (
    <Dialog
      open={props.open}
      onClose={props.onClose}
      testId="about-dialog"
      title={t('about.title')}
      actions={
        <>
          <Button icon={<Heart size={14} />} onClick={props.onDonate}>
            {t('help.donate')}
          </Button>
          <Button variant="primary" onClick={props.onClose}>
            {t('actions.close')}
          </Button>
        </>
      }
    >
      <div className="mb-3 flex items-center gap-3">
        <img src="/icon.svg" alt="" className="size-12" />
        <div>
          <div className="text-lg font-semibold text-ink">IDraft</div>
          <div className="text-[13px]">{t('about.tagline')}</div>
        </div>
      </div>
      <dl className="text-[13px]">
        <Row label={t('about.version')}>
          <span data-testid="about-version">{info?.version}</span>
          <span className="ml-2 text-ink-faint">
            {info?.official ? t('about.official') : t('about.unofficial')}
          </span>
        </Row>
        <Row label={t('about.platform')}>
          <span className="font-mono text-xs">
            {info?.platform}
            {info?.package ? ` · ${info.package}` : ''}
          </span>
        </Row>
        <Row label={t('about.publisher')}>
          {PUBLISHER} · <ExternalLink href={HOMEPAGE}>iga-pro.ru</ExternalLink>
        </Row>
        <Row label={t('about.source')}>
          <ExternalLink href={OFFICIAL_SOURCES[1].url}>{OFFICIAL_SOURCES[1].label}</ExternalLink>
        </Row>
        <Row label={t('about.license')}>
          <ExternalLink href={LICENSE_URL}>MIT</ExternalLink>
        </Row>
      </dl>
    </Dialog>
  );
}
