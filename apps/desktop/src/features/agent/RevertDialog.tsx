import { useEffect, useState } from 'react';
import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import type { RevertPlan, Target } from '../../lib/ipc';
import type { RunResult } from '../../stores/project';

export type RevertOutcome = 'reverted' | 'cancelled' | 'nothing' | 'failed';

type Run = (id: string, params?: object) => Promise<RunResult<unknown>>;

function targetLabel(t: TFunction, target: Target): string {
  return target.kind === 'meta'
    ? t('agent.targets.meta')
    : t('agent.targets.entity', { id: target.id });
}

/**
 * "Undo everything agents did". Reverts at once when nothing conflicts;
 * otherwise lists what the person changed after the agent and asks.
 */
export function RevertDialog({
  open,
  run,
  onDone,
}: {
  open: boolean;
  run: Run;
  onDone(outcome: RevertOutcome): void;
}) {
  const { t } = useTranslation();
  const [conflicts, setConflicts] = useState<Target[] | null>(null);

  const revert = async () => {
    const r = await run('agent_changes_revert', { include_conflicts: false });
    setConflicts(null);
    onDone(r.ok ? 'reverted' : 'failed');
  };

  useEffect(() => {
    if (!open) return;
    let live = true;
    void (async () => {
      const r = await run('agent_changes_summary');
      if (!live) return;
      if (!r.ok) return onDone('failed');
      const plan = r.value as RevertPlan;
      if (plan.steps === 0) return onDone('nothing');
      if (plan.conflicts.length === 0) return revert();
      setConflicts(plan.conflicts);
    })();
    return () => {
      live = false;
    };
    // Runs once per opening.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const cancel = () => {
    setConflicts(null);
    onDone('cancelled');
  };

  return (
    <Dialog
      open={open && conflicts !== null}
      title={t('agent.conflictsTitle')}
      onClose={cancel}
      testId="revert-conflicts"
      actions={
        <>
          <Button variant="ghost" onClick={cancel}>
            {t('agent.doNothing')}
          </Button>
          <Button variant="primary" onClick={() => void revert()}>
            {t('agent.revertRest')}
          </Button>
        </>
      }
    >
      <p className="text-[13px]">{t('agent.conflictsBody')}</p>
      <ul className="mt-2.5 list-disc space-y-0.5 pl-5 text-[13px] text-ink">
        {(conflicts ?? []).map((c) => (
          <li key={c.kind === 'meta' ? 'meta' : c.id}>{targetLabel(t, c)}</li>
        ))}
      </ul>
    </Dialog>
  );
}
