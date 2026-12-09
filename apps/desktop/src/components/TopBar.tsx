import { Bot, Command, Redo2, Save, Settings, Undo2 } from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { projectActions, stepLabel } from '../features/project/useProjectActions';
import { useProject } from '../stores/project';
import { IconButton } from './Button';

function ProjectName() {
  const { t } = useTranslation();
  const name = useProject((s) => s.state?.project?.name ?? '');
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(name);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (editing) input.current?.select();
  }, [editing]);

  const commit = async () => {
    setEditing(false);
    await projectActions.rename(draft);
  };

  if (editing) {
    return (
      <input
        ref={input}
        data-testid="project-name-input"
        value={draft}
        maxLength={200}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur();
          if (e.key === 'Escape') setEditing(false);
        }}
        className="h-7 w-64 rounded-md border border-gold bg-surface px-2 font-medium text-ink outline-none"
      />
    );
  }
  return (
    <button
      type="button"
      data-testid="project-name"
      title={t('project.renameHint')}
      onClick={() => {
        setDraft(name);
        setEditing(true);
      }}
      className="h-7 max-w-72 truncate rounded-md px-2 font-medium text-ink hover:bg-raised"
    >
      {name}
    </button>
  );
}

export function TopBar({
  onPalette,
  onSettings,
  onConnect,
  menu,
}: {
  onPalette(): void;
  onSettings(): void;
  onConnect(): void;
  menu?: ReactNode;
}) {
  const { t } = useTranslation();
  const state = useProject((s) => s.state);
  const project = state?.project;

  return (
    <header className="flex h-12 shrink-0 items-center gap-2 border-b border-line bg-surface px-3">
      <div className="flex items-center gap-2 pr-1">
        <img src="/icon.svg" alt="" className="size-6" />
        <span className="font-semibold tracking-tight">{t('app.name')}</span>
      </div>
      {project && (
        <>
          <span className="text-ink-faint">/</span>
          <ProjectName />
          <div className="ml-2 flex items-center">
            <IconButton
              data-testid="undo"
              label={
                state?.undo_label
                  ? t('actions.undoWhat', { what: stepLabel(state.undo_label, state.undo_origin) })
                  : t('actions.undo')
              }
              icon={<Undo2 size={17} />}
              disabled={!state?.can_undo}
              onClick={projectActions.undo}
            />
            <IconButton
              data-testid="redo"
              label={
                state?.redo_label
                  ? t('actions.redoWhat', { what: stepLabel(state.redo_label, state.redo_origin) })
                  : t('actions.redo')
              }
              icon={<Redo2 size={17} />}
              disabled={!state?.can_redo}
              onClick={projectActions.redo}
            />
            <IconButton
              data-testid="save"
              label={t('actions.save')}
              icon={<Save size={17} />}
              onClick={projectActions.save}
            />
          </div>
        </>
      )}
      <div className="flex-1" />
      <button
        type="button"
        data-testid="palette-open"
        onClick={onPalette}
        className="flex h-8 w-56 items-center gap-2 rounded-md border border-line bg-raised px-2.5 text-[13px] text-ink-faint hover:text-ink-soft"
      >
        <Command size={14} />
        <span className="flex-1 text-left">{t('actions.palette')}</span>
        <kbd className="font-mono text-[11px]">Ctrl K</kbd>
      </button>
      <IconButton
        data-testid="connect-open"
        label={t('connect.open')}
        icon={<Bot size={17} />}
        onClick={onConnect}
      />
      {menu}
      <IconButton
        data-testid="settings-open"
        label={t('actions.settings')}
        icon={<Settings size={17} />}
        onClick={onSettings}
      />
    </header>
  );
}
