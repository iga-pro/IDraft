import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
import { confirmClose, type ImportResult, type Origin } from '../../lib/ipc';
import { i18n } from '../../i18n';
import { projectStore } from '../../stores/project';
import { settingsStore } from '../../stores/settings';
import { pushToast } from '../../stores/toasts';
import { showImportReport } from '../schematic/ImportReport';
import type { ExportOptions } from '../schematic/ExportDialog';
import { askUnsaved } from './unsavedDialog';
import { needsDiscardConfirm } from './unsavedGuard';

const EXT = 'idraft';
const filters = () => [{ name: i18n.t('project.fileFilter'), extensions: [EXT] }];

function withExtension(path: string): string {
  return path.toLowerCase().endsWith(`.${EXT}`) ? path : `${path}.${EXT}`;
}

/** Every project action the window offers; all of them run registry commands. */
export const projectActions = {
  /** Resolves true when it is safe to replace or close the current project. */
  async confirmDiscard(): Promise<boolean> {
    const state = projectStore().getState().state;
    if (!needsDiscardConfirm(state)) return true;
    const choice = await askUnsaved(state!.project!.name);
    if (choice === 'cancel') return false;
    if (choice === 'save') return projectActions.save();
    return true;
  },

  async newProject(): Promise<void> {
    if (!(await projectActions.confirmDiscard())) return;
    await projectStore()
      .getState()
      .run('project_new', { name: i18n.t('project.untitled') });
  },

  async open(path?: string): Promise<void> {
    if (!(await projectActions.confirmDiscard())) return;
    const chosen =
      path ?? (await openDialog({ multiple: false, directory: false, filters: filters() }));
    if (typeof chosen !== 'string') return;
    const r = await projectStore().getState().run('project_open', { path: chosen });
    const settings = settingsStore().getState();
    if (r.ok) await settings.addRecent(chosen);
    else if (r.error.code === 'not_found') await settings.removeRecent(chosen);
  },

  /** Saves to the current file, asking for a path the first time. True on success. */
  async save(): Promise<boolean> {
    const project = projectStore().getState().state?.project;
    if (!project) return false;
    if (!project.path) return projectActions.saveAs();
    const r = await projectStore().getState().run('project_save', {});
    return r.ok;
  },

  async saveAs(): Promise<boolean> {
    const project = projectStore().getState().state?.project;
    if (!project) return false;
    const chosen = await saveDialog({
      filters: filters(),
      defaultPath: project.path ?? `${project.name}.${EXT}`,
    });
    if (!chosen) return false;
    const path = withExtension(chosen);
    const r = await projectStore().getState().run('project_save', { path });
    if (r.ok) await settingsStore().getState().addRecent(path);
    return r.ok;
  },

  async rename(name: string): Promise<void> {
    const current = projectStore().getState().state?.project?.name;
    if (name.trim() === '' || name.trim() === current) return;
    await projectStore().getState().run('project_set_name', { name });
  },

  /** Opens a KiCad schematic as a new project and shows what came in. */
  async importKicad(): Promise<void> {
    if (!(await projectActions.confirmDiscard())) return;
    const chosen = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: i18n.t('schematic.import.fileFilter'), extensions: ['kicad_sch'] }],
    });
    if (typeof chosen !== 'string') return;
    const r = await projectStore()
      .getState()
      .run<ImportResult>('import_kicad_schematic', { path: chosen });
    if (r.ok) showImportReport(r.value.report);
  },

  /** Asks where to save, then writes the schematic as PDF or SVG. */
  async exportSchematic(o: ExportOptions): Promise<void> {
    const project = projectStore().getState().state?.project;
    if (!project) return;
    const chosen = await saveDialog({
      filters: [{ name: o.format.toUpperCase(), extensions: [o.format] }],
      defaultPath: `${project.name}.${o.format}`,
    });
    if (!chosen) return;
    const path = chosen.toLowerCase().endsWith(`.${o.format}`) ? chosen : `${chosen}.${o.format}`;
    const r =
      o.format === 'pdf'
        ? await projectStore()
            .getState()
            .run('export_pdf', {
              path,
              monochrome: o.monochrome,
              ...(o.sheets ? { sheets: o.sheets } : {}),
            })
        : await projectStore()
            .getState()
            .run('export_svg', { path, ...(o.sheets ? { sheet: o.sheets[0] } : {}) });
    if (r.ok) pushToast({ kind: 'info', key: 'schematic.export.done', params: { path } });
  },

  undo: () =>
    projectStore()
      .getState()
      .run('undo')
      .then(() => undefined),
  redo: () =>
    projectStore()
      .getState()
      .run('redo')
      .then(() => undefined),

  /** Called when the shell reports a close request with unsaved changes. */
  async closeWindow(): Promise<void> {
    if (await projectActions.confirmDiscard()) await confirmClose();
  },
};

/**
 * Translated name of a history step: a command id or a free-form transaction
 * label. Steps made by an agent name the agent.
 */
export function stepLabel(label: string, origin?: Origin | null): string {
  const step = i18n.t(`commands.${label}.title`, { defaultValue: label });
  if (origin?.kind !== 'agent') return step;
  return i18n.t('history.agentStep', { client: origin.session, step });
}
