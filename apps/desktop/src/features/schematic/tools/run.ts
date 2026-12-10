// Sends a tool's commands to the core. Several go as one transaction, so
// one undo takes them all back; a failure rolls the rest back.
import { isCoreError } from '../../../lib/ipc';
import type { Toast } from '../../../stores/toasts';
import type { Command } from './types';

export interface RunDeps {
  execute(id: string, params: object): Promise<unknown>;
  /** Draws the sheet again from the core (after a refused edit). */
  loadSheet(): Promise<void>;
  toast(t: Omit<Toast, 'id'>): void;
}

/** `true` when every command went through. */
export async function runCommands(commands: Command[], deps: RunDeps): Promise<boolean> {
  if (!commands.length) return true;
  const group = commands.length > 1;
  let open = false;
  try {
    if (group) {
      await deps.execute('begin_transaction', {});
      open = true;
    }
    for (const c of commands) await deps.execute(c.id, c.params);
    if (group) {
      open = false;
      await deps.execute('commit_transaction', {});
    }
    return true;
  } catch (e) {
    if (open) await deps.execute('rollback_transaction', {}).catch(() => {});
    if (isCoreError(e) && e.code === 'busy') {
      // Someone else (an agent) is editing: put back what the tool showed.
      deps.toast({ kind: 'error', key: 'schematic.busy', detail: e.message });
      await deps.loadSheet();
    } else {
      deps.toast({
        kind: 'error',
        key: 'schematic.commandFailed',
        detail: isCoreError(e) ? e.message : String(e),
      });
    }
    return false;
  }
}
