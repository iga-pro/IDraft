import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import { isCoreError } from '../../lib/ipc';
import { pushToast } from '../../stores/toasts';

type Scope = 'unannotated' | 'all';
type Order = 'x_then_y' | 'y_then_x';

/** Numbers the parts (R1, R2, …) with `sch_annotate`; one undo step. */
export function AnnotateDialog({
  open,
  execute,
  onClose,
  onDone,
}: {
  open: boolean;
  execute(id: string, params: object): Promise<unknown>;
  onClose(): void;
  /** Called with how many references changed. */
  onDone(changed: number): void;
}) {
  const { t } = useTranslation();
  const [scope, setScope] = useState<Scope>('unannotated');
  const [order, setOrder] = useState<Order>('x_then_y');
  const [hundreds, setHundreds] = useState(false);
  const [busy, setBusy] = useState(false);

  const run = async () => {
    setBusy(true);
    try {
      const r = (await execute('sch_annotate', {
        scope,
        order,
        per_sheet_hundreds: hundreds,
      })) as { changed: unknown[] };
      onDone(r.changed.length);
    } catch (e) {
      pushToast({
        kind: 'error',
        key: 'schematic.commandFailed',
        detail: isCoreError(e) ? e.message : String(e),
      });
    } finally {
      setBusy(false);
    }
  };

  const radio = <T extends string>(
    name: string,
    value: T,
    current: T,
    set: (v: T) => void,
    label: string,
  ) => (
    <label className="flex items-center gap-2 text-[13px] text-ink">
      <input type="radio" name={name} checked={current === value} onChange={() => set(value)} />
      {label}
    </label>
  );

  return (
    <Dialog
      open={open}
      title={t('schematic.annotate.title')}
      onClose={onClose}
      testId="annotate-dialog"
      actions={
        <>
          <Button onClick={onClose}>{t('actions.cancel')}</Button>
          <Button variant="primary" disabled={busy} onClick={() => void run()}>
            {t('schematic.annotate.run')}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <fieldset className="flex flex-col gap-1.5">
          <legend className="mb-1 text-xs text-ink-faint">{t('schematic.annotate.scope')}</legend>
          {radio('scope', 'unannotated', scope, setScope, t('schematic.annotate.unannotated'))}
          {radio('scope', 'all', scope, setScope, t('schematic.annotate.all'))}
        </fieldset>
        <fieldset className="flex flex-col gap-1.5">
          <legend className="mb-1 text-xs text-ink-faint">{t('schematic.annotate.order')}</legend>
          {radio('order', 'x_then_y', order, setOrder, t('schematic.annotate.xThenY'))}
          {radio('order', 'y_then_x', order, setOrder, t('schematic.annotate.yThenX'))}
        </fieldset>
        <label className="flex items-center gap-2 text-[13px] text-ink">
          <input
            type="checkbox"
            checked={hundreds}
            onChange={(e) => setHundreds(e.target.checked)}
          />
          {t('schematic.annotate.hundreds')}
        </label>
      </div>
    </Dialog>
  );
}
