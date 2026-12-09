import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { StatusBar } from '../components/StatusBar';
import { Toaster } from '../components/Toast';
import { TopBar } from '../components/TopBar';
import { ProjectView } from '../features/project/ProjectView';
import { CommandPalette } from '../features/palette/CommandPalette';
import { UnsavedDialog } from '../features/project/unsavedDialog';
import { projectActions } from '../features/project/useProjectActions';
import { SettingsDialog } from '../features/settings/SettingsDialog';
import { StartScreen } from '../features/start/StartScreen';
import { setI18nLanguage } from '../i18n';
import { appInfo, onCloseRequested, onStateChanged } from '../lib/ipc';
import { projectStore, useProject } from '../stores/project';
import { useSettings } from '../stores/settings';
import { watchTheme } from '../theme/theme';
import { matchShortcut } from './shortcuts';

export function App() {
  const { t } = useTranslation();
  const hasProject = useProject((s) => s.state?.project != null);
  const loaded = useProject((s) => s.state !== null);
  const theme = useSettings((s) => s.theme);
  const language = useSettings((s) => s.language);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [version, setVersion] = useState<string | null>(null);

  useEffect(() => watchTheme(theme), [theme]);
  useEffect(() => {
    setI18nLanguage(language);
  }, [language]);

  useEffect(() => {
    const store = projectStore();
    store.getState().refresh();
    appInfo().then((i) => setVersion(i.version));
    const unlisteners = [
      onStateChanged((e) => store.getState().setState(e.state)),
      onCloseRequested(() => projectActions.closeWindow()),
    ];
    return () => unlisteners.forEach((u) => u.then((f) => f()));
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const action = matchShortcut(e);
      if (!action) return;
      // Inside text fields, let the field handle its own undo/redo.
      const editable = (e.target as HTMLElement | null)?.closest('input, textarea');
      if (editable && (action === 'undo' || action === 'redo')) return;
      e.preventDefault();
      const has = projectStore().getState().state?.project != null;
      switch (action) {
        case 'new':
          return void projectActions.newProject();
        case 'open':
          return void projectActions.open();
        case 'save':
          return void (has && projectActions.save());
        case 'saveAs':
          return void (has && projectActions.saveAs());
        case 'undo':
          return void (has && projectActions.undo());
        case 'redo':
          return void (has && projectActions.redo());
        case 'palette':
          return setPaletteOpen(true);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  if (!loaded) {
    return (
      <div className="flex h-full items-center justify-center text-ink-faint">
        {t('app.loading')}
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col">
      <TopBar onPalette={() => setPaletteOpen(true)} onSettings={() => setSettingsOpen(true)} />
      {hasProject ? <ProjectView /> : <StartScreen />}
      <StatusBar version={version} />
      <SettingsDialog open={settingsOpen} onClose={() => setSettingsOpen(false)} />
      <CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} />
      <UnsavedDialog />
      <Toaster />
    </div>
  );
}
