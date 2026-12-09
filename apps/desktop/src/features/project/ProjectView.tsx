import { CircuitBoard } from 'lucide-react';
import { useTranslation } from 'react-i18next';

export function ProjectView() {
  const { t } = useTranslation();
  return (
    <main className="pcb-grid flex flex-1 items-center justify-center p-8">
      <div className="max-w-md rounded-xl border border-dashed border-line bg-surface/80 p-6 text-center backdrop-blur-sm">
        <CircuitBoard className="mx-auto text-mask" size={32} strokeWidth={1.5} />
        <h2 className="mt-3 font-semibold">{t('project.editorsTitle')}</h2>
        <p className="mt-1.5 text-[13px] text-ink-soft">{t('project.editorsBody')}</p>
      </div>
    </main>
  );
}
