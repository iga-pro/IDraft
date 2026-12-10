import { FileDown, ListOrdered, ShieldCheck } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { executeCommand, isCoreError, type Violation } from '../../lib/ipc';
import { projectActions } from '../project/useProjectActions';
import { useProject } from '../../stores/project';
import { schematicStore, useSchematic } from '../../stores/schematic';
import { useSettings } from '../../stores/settings';
import { pushToast } from '../../stores/toasts';
import { AddSymbolDialog } from './AddSymbolDialog';
import { AnnotateDialog } from './AnnotateDialog';
import { AskTextDialog } from './AskTextDialog';
import { Canvas } from './Canvas';
import { ErcPanel } from './ErcPanel';
import { ExportDialog } from './ExportDialog';
import type { Action } from './keymaps';
import { PropertiesPanel } from './PropertiesPanel';
import { SheetTree } from './SheetTree';
import { Toolbar } from './Toolbar';
import { isToolAction, textNeeded } from './tools/controller';

/** Text offered when a tool that needs one starts. */
const DEFAULT_TEXT: Partial<Record<Action, string>> = { power: 'GND' };

/** A dialog of the schematic that the command palette can also open. */
export type SchematicDialog = 'annotate' | 'export';

/** Where a violation is: its sheet, centred, its objects selected and flashed. */
function jumpTo(v: Violation) {
  const s = schematicStore.getState();
  void s.focusOn(v).then(() => s.setHighlight(v.objects, 3));
}

/** The open project's schematic; follows the project as it is opened or replaced. */
export function SchematicView({
  dialog,
  onDialog,
}: {
  dialog: SchematicDialog | null;
  onDialog(d: SchematicDialog | null): void;
}) {
  const { t } = useTranslation();
  const projectId = useProject((s) => s.state?.project?.id ?? null);
  const tool = useSchematic((s) => s.tool);
  const preset = useSettings((s) => s.schematicKeys);
  const [asking, setAsking] = useState<Action | null>(null);
  const [adding, setAdding] = useState(false);
  const [ercOpen, setErcOpen] = useState(false);
  const sheets = useSchematic((s) => s.sheets);
  const sheet = useSchematic((s) => s.sheet);
  const problems = useSchematic(
    (s) => s.violations.filter((v) => !v.excluded && v.level !== 'off').length,
  );

  useEffect(() => {
    const store = schematicStore.getState();
    if (projectId === null) {
      store.clear();
      return;
    }
    store.loadSheet().catch((e: unknown) =>
      pushToast({
        kind: 'error',
        key: 'schematic.redrawFailed',
        detail: isCoreError(e) ? e.message : String(e),
      }),
    );
  }, [projectId]);

  /** Starts the tool an action names, asking first for the text it needs. */
  const onToolAction = (a: Action) => {
    if (a === 'add_symbol') setAdding(true);
    else if (textNeeded(a)) setAsking(a);
    else if (isToolAction(a)) schematicStore.getState().setTool(a);
  };

  return (
    <main className="flex min-h-0 min-w-0 flex-1">
      <Toolbar
        tool={tool}
        preset={preset}
        onAction={onToolAction}
        onSelect={() => schematicStore.getState().setTool('select')}
      />
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <div className="flex h-10 shrink-0 items-center gap-1 border-b border-line bg-surface px-2">
          <span className="truncate px-1 text-[13px] text-ink-soft">
            {sheetPath(sheets, sheet)}
          </span>
          <div className="ml-auto flex items-center gap-1">
            <HeaderButton
              testId="sch-erc"
              pressed={ercOpen}
              icon={<ShieldCheck size={15} />}
              label={t('schematic.actions.erc')}
              title={t('schematic.actions.ercHint')}
              badge={problems}
              onClick={() => setErcOpen((o) => !o)}
            />
            <HeaderButton
              icon={<ListOrdered size={15} />}
              label={t('schematic.actions.annotate')}
              onClick={() => onDialog('annotate')}
            />
            <HeaderButton
              icon={<FileDown size={15} />}
              label={t('schematic.actions.export')}
              onClick={() => onDialog('export')}
            />
          </div>
        </div>
        <Canvas onToolAction={onToolAction} />
        {ercOpen && (
          <div className="flex h-64 shrink-0 flex-col border-t border-line bg-surface p-3">
            <ErcPanel onJump={jumpTo} />
          </div>
        )}
      </div>
      <div className="flex w-64 shrink-0 flex-col border-l border-line bg-surface">
        <div className="max-h-[40%] shrink-0 overflow-y-auto border-b border-line p-4">
          <SheetTree
            sheets={sheets}
            current={sheet}
            onOpen={(id) => void schematicStore.getState().loadSheet(id)}
          />
        </div>
        <PropertiesPanel />
      </div>
      <AnnotateDialog
        key={dialog === 'annotate' ? 'open' : 'closed'}
        open={dialog === 'annotate'}
        execute={executeCommand}
        onClose={() => onDialog(null)}
        onDone={(count) => {
          onDialog(null);
          pushToast({
            kind: 'info',
            key: 'schematic.annotate.done',
            params: { count: String(count) },
          });
        }}
      />
      <ExportDialog
        key={dialog === 'export' ? 'export-open' : 'export-closed'}
        open={dialog === 'export'}
        current={sheet}
        onClose={() => onDialog(null)}
        onExport={(o) => {
          onDialog(null);
          void projectActions.exportSchematic(o);
        }}
      />
      <AskTextDialog
        key={asking ?? 'none'}
        open={asking !== null}
        title={asking ? t(`schematic.ask.${asking}`) : ''}
        initial={(asking && DEFAULT_TEXT[asking]) ?? ''}
        onClose={() => setAsking(null)}
        onSubmit={(text) => {
          if (asking) schematicStore.getState().setTool(asking, { text });
          setAsking(null);
        }}
      />
      <AddSymbolDialog
        open={adding}
        onClose={() => setAdding(false)}
        onPick={(place) => {
          schematicStore.getState().setTool('place', { place });
          setAdding(false);
        }}
      />
    </main>
  );
}

/** "Root / Power / LDO": the shown sheet and the sheets above it. */
function sheetPath(
  sheets: { id: string; name: string; parent: string | null }[],
  id: string | null,
) {
  const names: string[] = [];
  let at = sheets.find((s) => s.id === id);
  while (at) {
    names.unshift(at.name);
    const parent = at.parent;
    at = parent ? sheets.find((s) => s.id === parent) : undefined;
  }
  return names.join(' / ');
}

function HeaderButton({
  testId,
  icon,
  label,
  title,
  pressed,
  badge,
  onClick,
}: {
  testId?: string;
  icon: React.ReactNode;
  label: string;
  title?: string;
  pressed?: boolean;
  badge?: number;
  onClick(): void;
}) {
  return (
    <button
      type="button"
      data-testid={testId}
      aria-pressed={pressed}
      title={title ?? label}
      onClick={onClick}
      className={`inline-flex h-7 items-center gap-1.5 rounded-md px-2 text-[13px] ${
        pressed ? 'bg-raised font-medium text-ink' : 'text-ink-soft hover:bg-raised hover:text-ink'
      }`}
    >
      {icon}
      {label}
      {badge ? (
        <span className="rounded-full bg-danger px-1.5 text-[11px] leading-4 font-semibold text-white">
          {badge}
        </span>
      ) : null}
    </button>
  );
}
