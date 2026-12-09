import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import type { RevertPlan } from '../../lib/ipc';
import type { RunResult } from '../../stores/project';
import { RevertDialog } from './RevertDialog';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

function runner(plan: RevertPlan) {
  return vi.fn(async (...args: [id: string, params?: object]): Promise<RunResult<unknown>> => {
    if (args[0] === 'agent_changes_summary') return { ok: true, value: plan };
    return { ok: true, value: { reverted: 1, skipped: 0 } };
  });
}

describe('RevertDialog', () => {
  it('reverts at once when nothing conflicts', async () => {
    const run = runner({ steps: 2, targets: [{ kind: 'meta' }], conflicts: [] });
    const onDone = vi.fn();
    render(<RevertDialog open run={run} onDone={onDone} />);
    await waitFor(() => expect(onDone).toHaveBeenCalled());
    expect(run.mock.calls.map((c) => c[0])).toEqual([
      'agent_changes_summary',
      'agent_changes_revert',
    ]);
    expect(run.mock.calls[1][1]).toEqual({ include_conflicts: false });
    expect(screen.queryByTestId('revert-conflicts')).toBeNull();
  });

  it('asks first when the person changed the same objects later', async () => {
    const run = runner({
      steps: 3,
      targets: [{ kind: 'meta' }, { kind: 'entity', id: 'n1' }],
      conflicts: [{ kind: 'meta' }],
    });
    const onDone = vi.fn();
    render(<RevertDialog open run={run} onDone={onDone} />);
    const dialog = await screen.findByTestId('revert-conflicts');
    expect(dialog.textContent).toContain('Project name and settings');
    expect(run).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: 'Do nothing' }));
    expect(onDone).toHaveBeenCalledTimes(1);
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('reverts the rest when asked', async () => {
    const run = runner({ steps: 1, targets: [{ kind: 'meta' }], conflicts: [{ kind: 'meta' }] });
    const onDone = vi.fn();
    render(<RevertDialog open run={run} onDone={onDone} />);
    await screen.findByTestId('revert-conflicts');
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Revert the rest' }));
    });
    expect(run.mock.calls[1]).toEqual(['agent_changes_revert', { include_conflicts: false }]);
    expect(onDone).toHaveBeenCalled();
  });

  it('says so when agents changed nothing', async () => {
    const run = runner({ steps: 0, targets: [], conflicts: [] });
    const onDone = vi.fn();
    render(<RevertDialog open run={run} onDone={onDone} />);
    await waitFor(() => expect(onDone).toHaveBeenCalledWith('nothing'));
    expect(run).toHaveBeenCalledTimes(1);
  });
});
