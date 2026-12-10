import { useEffect } from 'react';
import { isCoreError } from '../../lib/ipc';
import { useProject } from '../../stores/project';
import { schematicStore } from '../../stores/schematic';
import { pushToast } from '../../stores/toasts';
import { Canvas } from './Canvas';

/** The open project's schematic; follows the project as it is opened or replaced. */
export function SchematicView() {
  const projectId = useProject((s) => s.state?.project?.id ?? null);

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

  return (
    <main className="flex min-h-0 min-w-0 flex-1 flex-col">
      <Canvas />
    </main>
  );
}
