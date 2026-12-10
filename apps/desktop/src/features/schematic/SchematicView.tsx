import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { isCoreError } from '../../lib/ipc';
import { useProject } from '../../stores/project';
import { schematicStore, useSchematic } from '../../stores/schematic';
import { useSettings } from '../../stores/settings';
import { pushToast } from '../../stores/toasts';
import { AddSymbolDialog } from './AddSymbolDialog';
import { AskTextDialog } from './AskTextDialog';
import { Canvas } from './Canvas';
import type { Action } from './keymaps';
import { PropertiesPanel } from './PropertiesPanel';
import { Toolbar } from './Toolbar';
import { isToolAction, textNeeded } from './tools/controller';

/** Text offered when a tool that needs one starts. */
const DEFAULT_TEXT: Partial<Record<Action, string>> = { power: 'GND' };

/** The open project's schematic; follows the project as it is opened or replaced. */
export function SchematicView() {
  const { t } = useTranslation();
  const projectId = useProject((s) => s.state?.project?.id ?? null);
  const tool = useSchematic((s) => s.tool);
  const preset = useSettings((s) => s.schematicKeys);
  const [asking, setAsking] = useState<Action | null>(null);
  const [adding, setAdding] = useState(false);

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
        <Canvas onToolAction={onToolAction} />
      </div>
      <PropertiesPanel />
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
