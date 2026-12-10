import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { executeCommand, isCoreError, type ErcReport, type Violation } from '../../lib/ipc';
import { schematicStore, useSchematic } from '../../stores/schematic';
import { pushToast } from '../../stores/toasts';

type Execute = (id: string, params: object) => Promise<unknown>;

const GROUPS = ['error', 'warning', 'intended'] as const;
type Group = (typeof GROUPS)[number];

const groupOf = (v: Violation): Group | null =>
  v.excluded ? 'intended' : v.level === 'off' ? null : v.level;

/**
 * The ERC panel: runs the check, lists what it found by level, jumps to a
 * violation on click and lets the person mark one as intended, with a reason.
 */
export function ErcPanel({
  execute = executeCommand,
  onJump,
}: {
  execute?: Execute;
  onJump(v: Violation): void;
}) {
  const { t } = useTranslation();
  const violations = useSchematic((s) => s.violations);
  const [ran, setRan] = useState(false);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const [excluding, setExcluding] = useState<string | null>(null);
  const [comment, setComment] = useState('');

  const fail = (e: unknown) =>
    pushToast({
      kind: 'error',
      key: 'schematic.commandFailed',
      detail: isCoreError(e) ? e.message : String(e),
    });

  const load = async (id: 'run_erc' | 'get_violations') => {
    const r = (await execute(id, {})) as ErcReport;
    schematicStore.getState().setViolations(r.violations);
    setRan(true);
  };

  const check = async () => {
    setBusy(true);
    try {
      await load('run_erc');
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };

  const exclude = async (id: string) => {
    try {
      await execute('erc_exclude', { id, comment: comment.trim() });
      setExcluding(null);
      setComment('');
      await load('get_violations');
    } catch (e) {
      fail(e);
    }
  };

  const unexclude = async (id: string) => {
    try {
      await execute('erc_unexclude', { id });
      await load('get_violations');
    } catch (e) {
      fail(e);
    }
  };

  const texts = (v: Violation) => ({
    title: t(`erc.${v.rule}.title`, { defaultValue: v.rule }),
    why: t(`erc.${v.rule}.why`, { ...v.params, defaultValue: v.message }),
    fix: t(`erc.${v.rule}.fix`, { defaultValue: '' }),
  });

  const item = (v: Violation) => {
    const { title, why, fix } = texts(v);
    const expanded = open === v.id;
    return (
      <li key={v.id} className="rounded-md border border-line bg-surface">
        <button
          type="button"
          className="flex w-full flex-col items-start gap-0.5 px-2.5 py-1.5 text-left hover:bg-raised"
          onClick={() => {
            setOpen(v.id);
            onJump(v);
          }}
        >
          <span className="text-[13px] font-medium text-ink">{title}</span>
          <span className="text-xs text-ink-soft">{why}</span>
        </button>
        {expanded && (
          <div className="flex flex-col gap-2 border-t border-line px-2.5 py-2 text-xs">
            {fix && (
              <p>
                <span className="font-medium text-ink">{t('schematic.ercPanel.fix')}</span> {fix}
              </p>
            )}
            {v.excluded ? (
              <Button size="sm" variant="ghost" onClick={() => void unexclude(v.id)}>
                {t('schematic.ercPanel.unexclude')}
              </Button>
            ) : excluding === v.id ? (
              <div className="flex flex-col gap-1.5">
                <label className="flex flex-col gap-1">
                  <span className="text-ink-faint">{t('schematic.ercPanel.why')}</span>
                  <input
                    autoFocus
                    value={comment}
                    onChange={(e) => setComment(e.target.value)}
                    className="rounded-md border border-line bg-raised px-2 py-1 text-[13px] text-ink outline-none focus:border-mask"
                  />
                </label>
                <div className="flex gap-1.5">
                  <Button
                    size="sm"
                    variant="primary"
                    disabled={comment.trim() === ''}
                    onClick={() => void exclude(v.id)}
                  >
                    {t('schematic.ercPanel.confirm')}
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => setExcluding(null)}>
                    {t('actions.cancel')}
                  </Button>
                </div>
              </div>
            ) : (
              <Button
                size="sm"
                variant="ghost"
                className="self-start"
                onClick={() => {
                  setExcluding(v.id);
                  setComment('');
                }}
              >
                {t('schematic.ercPanel.markIntended')}
              </Button>
            )}
          </div>
        )}
      </li>
    );
  };

  const grouped = new Map<Group, Violation[]>(GROUPS.map((g) => [g, []]));
  for (const v of violations) {
    const g = groupOf(v);
    if (g) grouped.get(g)!.push(v);
  }
  const shown = GROUPS.filter((g) => grouped.get(g)!.length > 0);

  return (
    <section
      data-testid="erc-panel"
      aria-label={t('schematic.ercPanel.title')}
      className="flex min-h-0 flex-col gap-2 text-[13px] text-ink-soft"
    >
      <div className="flex items-center gap-2">
        <h2 className="text-[13px] font-semibold text-ink">{t('schematic.ercPanel.title')}</h2>
        <Button
          size="sm"
          variant="primary"
          className="ml-auto"
          data-testid="erc-check"
          disabled={busy}
          onClick={() => void check()}
        >
          {t('schematic.ercPanel.check')}
        </Button>
      </div>
      <p className="text-xs text-ink-faint">{t('schematic.ercPanel.honesty')}</p>
      {!ran && violations.length === 0 ? (
        <p className="text-xs">{t('schematic.ercPanel.notRun')}</p>
      ) : shown.length === 0 ? (
        <p data-testid="erc-clean" className="text-xs">
          {t('schematic.ercPanel.clean')}
        </p>
      ) : (
        <div className="flex min-h-0 flex-col gap-3 overflow-y-auto">
          {shown.map((g) => {
            const list = grouped.get(g)!;
            const name = t(`schematic.ercPanel.${g}`, { count: list.length });
            return (
              <div
                key={g}
                role="group"
                aria-label={name}
                data-testid={`erc-group-${g}`}
                className="flex flex-col gap-1.5"
              >
                <h3
                  className={`text-xs font-semibold ${
                    g === 'error' ? 'text-danger' : g === 'warning' ? 'text-ink' : 'text-ink-faint'
                  }`}
                >
                  {name}
                </h3>
                <ul className="flex flex-col gap-1.5">{list.map(item)}</ul>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
