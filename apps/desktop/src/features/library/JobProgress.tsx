import { LoaderCircle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { JobStatus } from '../../lib/ipc';

const isActive = (j: JobStatus) => j.state === 'queued' || j.state === 'running';

/** The running library job, for the status bar; nothing when idle. */
export function JobProgress({ jobs }: { jobs: JobStatus[] }) {
  const { t } = useTranslation();
  const active = jobs.filter(isActive);
  if (active.length === 0) return null;
  const job = active.find((j) => j.state === 'running');
  const percent = job ? Math.round(Math.min(1, Math.max(0, job.progress)) * 100) : 0;
  return (
    <span data-testid="library-job" className="flex items-center gap-1.5" role="status">
      <LoaderCircle size={12} className="animate-spin text-mask motion-reduce:animate-none" />
      {job
        ? t('library.job.label', { what: t(`library.job.${job.kind}`), percent })
        : t('library.job.queued')}
      {active.length > 1 && (
        <span className="text-ink-faint">
          {t('library.job.more', { count: active.length - 1 })}
        </span>
      )}
      {job && (
        <span className="h-1 w-16 overflow-hidden rounded-full bg-line" aria-hidden>
          <span className="block h-full bg-mask" style={{ width: `${percent}%` }} />
        </span>
      )}
    </span>
  );
}
