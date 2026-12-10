import { Circle, CircleCheck } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useProject } from '../stores/project';
import { saveStateOf } from './saveState';

export function StatusBar({ version, children }: { version: string | null; children?: ReactNode }) {
  const { t } = useTranslation();
  const project = useProject((s) => s.state?.project);

  let saveState: ReactNode = null;
  if (project) {
    const state = saveStateOf(project);
    if (state === 'unsaved' || state === 'notSavedYet') {
      saveState = (
        <span data-testid="status-dirty" className="flex items-center gap-1.5 text-gold">
          <Circle size={8} fill="currentColor" />
          {t(`project.${state}`)}
        </span>
      );
    } else if (state === 'noFile') {
      saveState = (
        <span data-testid="status-no-file" className="flex items-center gap-1.5">
          <Circle size={8} />
          {t('project.notSavedYet')}
        </span>
      );
    } else {
      saveState = (
        <span className="flex items-center gap-1.5">
          <CircleCheck size={12} className="text-mask" />
          {t('project.saved')}
        </span>
      );
    }
  }

  return (
    <footer className="flex h-7 shrink-0 items-center gap-4 border-t border-line bg-surface px-3 text-xs text-ink-soft">
      {saveState}
      {project?.path && (
        <span className="truncate font-mono text-ink-faint" title={project.path}>
          {project.path}
        </span>
      )}
      <div className="flex-1" />
      {children}
      {version && <span data-testid="status-version">{t('status.version', { version })}</span>}
    </footer>
  );
}
