import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { HelpMenu, type HelpItem } from '../components/HelpMenu';
import { StatusBar } from '../components/StatusBar';
import { Toaster } from '../components/Toast';
import { TopBar } from '../components/TopBar';
import { JobProgress } from '../features/library/JobProgress';
import { LibraryView } from '../features/library/LibraryView';
import { ImportReportDialog, useImportReport } from '../features/schematic/ImportReport';
import { SchematicView, type SchematicDialog } from '../features/schematic/SchematicView';
import { SideRail, type MainView } from '../features/library/SideRail';
import { AboutDialog } from '../features/about/AboutDialog';
import { ConnectDialog } from '../features/connect/ConnectDialog';
import { AgentIndicator } from '../features/agent/AgentIndicator';
import { AgentPanel } from '../features/agent/AgentPanel';
import { BusyBanner } from '../features/agent/BusyBanner';
import { RevertDialog, type RevertOutcome } from '../features/agent/RevertDialog';
import { DonateDialog } from '../features/donate/DonateDialog';
import { IntegrityBadge } from '../features/integrity/IntegrityBadge';
import { IntegrityWarning } from '../features/integrity/IntegrityWarning';
import { UpdateBanner } from '../features/update/UpdateBanner';
import { Welcome } from '../features/firstRun/Welcome';
import { CommandPalette } from '../features/palette/CommandPalette';
import { UnsavedDialog } from '../features/project/unsavedDialog';
import { projectActions } from '../features/project/useProjectActions';
import { SettingsDialog } from '../features/settings/SettingsDialog';
import { StartScreen } from '../features/start/StartScreen';
import { setI18nLanguage } from '../i18n';
import {
  abortTransaction,
  appInfo,
  isCoreError,
  integrityStatus,
  isTampered,
  onCloseRequested,
  onHighlight,
  onAgentActivity,
  onIntegrityChecked,
  onStateChanged,
  updateCheck,
  type AppInfo,
  type UpdateInfo,
  type Verdict,
} from '../lib/ipc';
import { agentStore } from '../stores/agent';
import { libraryStore, useLibrary } from '../stores/library';
import { projectStore, useProject } from '../stores/project';
import { schematicStore } from '../stores/schematic';
import { pushToast } from '../stores/toasts';
import { useSettings } from '../stores/settings';
import { watchTheme } from '../theme/theme';
import { matchShortcut } from './shortcuts';

const AGENT_POLL_MS = 10_000;

function reportSchematicError(e: unknown) {
  pushToast({
    kind: 'error',
    key: 'schematic.redrawFailed',
    detail: isCoreError(e) ? e.message : String(e),
  });
}
const NO_JOBS: never[] = [];

export function App() {
  const { t } = useTranslation();
  const hasProject = useProject((s) => s.state?.project != null);
  const loaded = useProject((s) => s.state !== null);
  const theme = useSettings((s) => s.theme);
  const language = useSettings((s) => s.language);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [help, setHelp] = useState<HelpItem | null>(null);
  const [verdict, setVerdict] = useState<Verdict | null>(null);
  const [warningClosed, setWarningClosed] = useState(false);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [agentPanelOpen, setAgentPanelOpen] = useState(false);
  const [connectOpen, setConnectOpen] = useState(false);
  const [reverting, setReverting] = useState(false);
  const [view, setView] = useState<MainView>('schematic');
  const [schDialog, setSchDialog] = useState<SchematicDialog | null>(null);
  const importReport = useImportReport((s) => s.report);
  const libraryJobs = useLibrary((s) => s.overview?.jobs ?? NO_JOBS);
  const transactionOwner = useProject((s) => s.state?.transaction_owner ?? null);
  const firstRunAcknowledged = useSettings((s) => s.firstRunAcknowledged);
  const acknowledgeFirstRun = useSettings((s) => s.acknowledgeFirstRun);

  useEffect(() => watchTheme(theme), [theme]);
  useEffect(() => {
    setI18nLanguage(language);
  }, [language]);

  useEffect(() => {
    const store = projectStore();
    store.getState().refresh();
    appInfo().then(setInfo);
    integrityStatus().then((v) => setVerdict((cur) => cur ?? v));
    // Update check failures (offline, rate limits) are silent: the app works without it.
    updateCheck()
      .then(setUpdate)
      .catch((e) => console.warn('update check failed', e));
    const agents = agentStore();
    void agents.getState().refresh();
    // Libraries are re-checked at start-up; this shows that job's progress.
    void libraryStore().getState().refresh();
    // Presence ("connected") fades after 2 minutes of silence; poll to notice.
    const poll = setInterval(() => void agents.getState().refresh(), AGENT_POLL_MS);
    const unlisteners = [
      onStateChanged((e) => {
        store.getState().setState(e.state);
        const sch = schematicStore.getState();
        void sch
          .applyChanged(e.changed)
          .then(() => sch.flashAgentChanges(e))
          .catch(reportSchematicError);
      }),
      onHighlight((h) => schematicStore.getState().setHighlight(h.ids, h.seconds)),
      onAgentActivity((e) => agents.getState().push(e)),
      onCloseRequested(() => projectActions.closeWindow()),
      onIntegrityChecked(setVerdict),
    ];
    return () => {
      clearInterval(poll);
      unlisteners.forEach((u) => u.then((f) => f()));
    };
  }, []);

  const onReverted = (outcome: RevertOutcome) => {
    setReverting(false);
    if (outcome === 'reverted') pushToast({ kind: 'info', key: 'agent.reverted' });
    if (outcome === 'nothing') pushToast({ kind: 'info', key: 'agent.nothing' });
  };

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
          setView('schematic');
          return void projectActions.newProject();
        case 'open':
          setView('schematic');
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
      <TopBar
        onPalette={() => setPaletteOpen(true)}
        onSettings={() => setSettingsOpen(true)}
        onConnect={() => setConnectOpen(true)}
        menu={<HelpMenu onSelect={setHelp} />}
      />
      <div className="flex min-h-0 flex-1">
        <SideRail view={view} onChange={setView} />
        {view === 'library' ? (
          <LibraryView
            onPlace={
              hasProject
                ? (place) => {
                    schematicStore.getState().setTool('place', { place });
                    setView('schematic');
                  }
                : undefined
            }
          />
        ) : hasProject ? (
          <SchematicView dialog={schDialog} onDialog={setSchDialog} />
        ) : (
          <StartScreen />
        )}
      </div>
      <StatusBar version={info?.version ?? null}>
        <AgentIndicator
          onOpenPanel={() => setAgentPanelOpen((o) => !o)}
          onOpenSettings={() => setSettingsOpen(true)}
        />
        <JobProgress jobs={libraryJobs} />
        <IntegrityBadge verdict={verdict} />
      </StatusBar>
      <SettingsDialog open={settingsOpen} onClose={() => setSettingsOpen(false)} />
      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        uiActions={[
          {
            id: 'ui.connect_ai',
            title: t('connect.title'),
            description: t('connect.paletteDescription'),
            run: () => setConnectOpen(true),
          },
          {
            id: 'ui.import_kicad',
            title: t('schematic.import.action'),
            description: t('schematic.import.description'),
            run: () => {
              setView('schematic');
              void projectActions.importKicad();
            },
          },
          ...(hasProject
            ? [
                {
                  id: 'ui.export_schematic',
                  title: t('schematic.export.action'),
                  description: t('schematic.export.description'),
                  run: () => {
                    setView('schematic');
                    setSchDialog('export');
                  },
                },
                {
                  id: 'ui.annotate',
                  title: t('schematic.annotate.title'),
                  description: t('schematic.actions.annotateDescription'),
                  run: () => {
                    setView('schematic');
                    setSchDialog('annotate');
                  },
                },
              ]
            : []),
        ]}
      />
      <ConnectDialog open={connectOpen} onClose={() => setConnectOpen(false)} />
      <AboutDialog
        open={help === 'about'}
        info={info}
        onClose={() => setHelp(null)}
        onDonate={() => setHelp('donate')}
      />
      <DonateDialog open={help === 'donate'} onClose={() => setHelp(null)} />
      <Welcome
        acknowledged={firstRunAcknowledged}
        sourcesOpen={help === 'sources'}
        onAcknowledge={() => {
          setHelp(null);
          void acknowledgeFirstRun();
        }}
      />
      <UnsavedDialog />
      <ImportReportDialog
        report={importReport}
        onClose={() => useImportReport.setState({ report: null })}
      />
      <AgentPanel
        open={agentPanelOpen}
        onClose={() => setAgentPanelOpen(false)}
        onRevert={() => setReverting(true)}
      />
      <RevertDialog
        open={reverting}
        run={(id, params) => projectStore().getState().run(id, params)}
        onDone={onReverted}
      />
      <BusyBanner owner={transactionOwner} abort={abortTransaction} />
      {update && !isTampered(verdict) && (
        <UpdateBanner info={update} onDismiss={() => setUpdate(null)} />
      )}
      {isTampered(verdict) && !warningClosed && (
        <IntegrityWarning onClose={() => setWarningClosed(true)} />
      )}
      <Toaster />
    </div>
  );
}
