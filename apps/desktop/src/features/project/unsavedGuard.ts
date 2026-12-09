import type { EngineState } from '../../lib/ipc';

/** True when replacing or closing the project would lose unsaved changes. */
export function needsDiscardConfirm(state: EngineState | null): boolean {
  return state?.project?.dirty === true;
}
