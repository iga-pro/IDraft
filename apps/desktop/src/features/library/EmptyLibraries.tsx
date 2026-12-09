import { Download, FolderPlus, HardDrive, Library } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { ExternalLink } from '../../components/ExternalLink';

export const KICAD_LICENSE_URL =
  'https://gitlab.com/kicad/libraries/kicad-symbols/-/blob/10.0.8/LICENSE.md';

/** First visit to the libraries: where to take them from. */
export function EmptyLibraries({
  detected,
  busy,
  onInstall,
  onUseKicad,
  onAddFolder,
}: {
  /** Folders of KiCad installations found on this computer. */
  detected: string[];
  /** A library job is queued or running. */
  busy: boolean;
  onInstall(): void;
  onUseKicad(path: string): void;
  onAddFolder(): void;
}) {
  const { t } = useTranslation();
  return (
    <div className="pcb-grid flex flex-1 items-center justify-center overflow-y-auto p-8">
      <section
        data-testid="empty-libraries"
        className="w-full max-w-lg rounded-xl border border-line bg-surface p-7 shadow-sm"
      >
        <Library className="text-mask" size={28} strokeWidth={1.5} />
        <h2 className="mt-3 text-lg font-semibold">{t('library.emptyTitle')}</h2>
        <p className="mt-1.5 text-[13px] text-ink-soft">{t('library.emptyBody')}</p>
        <div className="mt-5 flex flex-col items-stretch gap-2">
          <Button
            variant="primary"
            data-testid="install-official"
            disabled={busy}
            onClick={onInstall}
            icon={<Download size={16} />}
          >
            {t('library.installOfficial')}
          </Button>
          {detected.map((path) => (
            <Button
              key={path}
              data-testid="use-kicad"
              disabled={busy}
              onClick={() => onUseKicad(path)}
              icon={<HardDrive size={16} />}
              className="min-w-0"
            >
              <span className="truncate">{t('library.useKicad', { path })}</span>
            </Button>
          ))}
          <Button
            variant="ghost"
            data-testid="add-folder"
            disabled={busy}
            onClick={onAddFolder}
            icon={<FolderPlus size={16} />}
          >
            {t('library.addFolder')}
          </Button>
        </div>
        <p className="mt-5 border-t border-line pt-4 text-xs text-ink-faint">
          {t('library.licenseLine')}{' '}
          <ExternalLink href={KICAD_LICENSE_URL} testId="kicad-license">
            {t('library.licenseLink')}
          </ExternalLink>
        </p>
      </section>
    </div>
  );
}
