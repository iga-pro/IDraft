import { FileInput, FilePlus2, FolderOpen, X } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useSettings } from '../../stores/settings';
import { projectActions } from '../project/useProjectActions';

function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

function BigAction(props: {
  testId: string;
  icon: ReactNode;
  title: string;
  hint: string;
  onClick(): void;
}) {
  return (
    <button
      type="button"
      data-testid={props.testId}
      onClick={props.onClick}
      className="group flex flex-1 flex-col items-start gap-3 rounded-xl border border-line bg-surface p-5 text-left shadow-sm transition hover:-translate-y-0.5 hover:border-mask hover:shadow-md"
    >
      <span className="flex size-10 items-center justify-center rounded-lg bg-mask-soft text-mask">
        {props.icon}
      </span>
      <span>
        <span className="block font-semibold text-ink">{props.title}</span>
        <span className="block text-[13px] text-ink-soft">{props.hint}</span>
      </span>
    </button>
  );
}

export function StartScreen() {
  const { t } = useTranslation();
  const recent = useSettings((s) => s.recentProjects);
  const removeRecent = useSettings((s) => s.removeRecent);

  return (
    <main className="pcb-grid flex flex-1 items-center justify-center overflow-auto p-8">
      <div className="w-full max-w-xl">
        <h1 className="text-3xl font-semibold tracking-tight">{t('start.title')}</h1>
        <p className="mt-2 max-w-lg text-ink-soft">{t('start.subtitle')}</p>
        <div className="mt-7 flex gap-4">
          <BigAction
            testId="new-project"
            icon={<FilePlus2 size={20} />}
            title={t('start.newProject')}
            hint={t('start.newProjectHint')}
            onClick={projectActions.newProject}
          />
          <BigAction
            testId="open-project"
            icon={<FolderOpen size={20} />}
            title={t('start.openProject')}
            hint={t('start.openProjectHint')}
            onClick={() => projectActions.open()}
          />
        </div>
        <button
          type="button"
          data-testid="import-kicad"
          onClick={() => void projectActions.importKicad()}
          className="mt-3 inline-flex items-center gap-2 rounded-md px-2 py-1 text-[13px] text-ink-soft hover:bg-raised hover:text-ink"
        >
          <FileInput size={15} />
          {t('schematic.import.action')}
        </button>
        <section className="mt-8">
          <h2 className="mb-2 text-xs font-semibold tracking-wider text-ink-faint uppercase">
            {t('start.recent')}
          </h2>
          {recent.length === 0 ? (
            <p className="text-[13px] text-ink-faint">{t('start.noRecent')}</p>
          ) : (
            <ul className="overflow-hidden rounded-lg border border-line bg-surface">
              {recent.map((path) => (
                <li
                  key={path}
                  className="group flex items-center border-b border-line last:border-b-0"
                >
                  <button
                    type="button"
                    onClick={() => projectActions.open(path)}
                    className="min-w-0 flex-1 px-3.5 py-2.5 text-left hover:bg-raised"
                  >
                    <span className="block truncate font-medium">{fileName(path)}</span>
                    <span className="block truncate font-mono text-xs text-ink-faint">{path}</span>
                  </button>
                  <button
                    type="button"
                    aria-label={t('start.removeRecent')}
                    title={t('start.removeRecent')}
                    onClick={() => removeRecent(path)}
                    className="mr-2 rounded p-1 text-ink-faint opacity-0 group-hover:opacity-100 hover:text-ink"
                  >
                    <X size={14} />
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </main>
  );
}
