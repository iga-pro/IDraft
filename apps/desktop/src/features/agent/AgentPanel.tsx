import { Check, CircleAlert, RotateCcw, X } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, IconButton } from '../../components/Button';
import type { ActivityEntry } from '../../lib/ipc';
import { useAgent } from '../../stores/agent';
import { stepLabel } from '../project/useProjectActions';

function time(ms: number, lang: string): string {
  return new Date(ms).toLocaleTimeString(lang, {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

function Call({
  entry,
  open,
  onToggle,
}: {
  entry: ActivityEntry;
  open: boolean;
  onToggle(): void;
}) {
  const { t, i18n } = useTranslation();
  return (
    <li className="border-b border-line/70 last:border-0">
      <button
        type="button"
        data-testid="agent-call"
        data-tool={entry.tool}
        aria-expanded={open}
        onClick={onToggle}
        className="grid w-full grid-cols-[auto_1fr_auto] items-baseline gap-x-2.5 px-4 py-2 text-left hover:bg-raised"
      >
        <span className="font-mono text-[11px] text-ink-faint">
          {time(entry.at_ms, i18n.language)}
        </span>
        <span className="min-w-0">
          <span className="block truncate text-[13px] text-ink">{stepLabel(entry.tool)}</span>
          <span className="block truncate text-[11px] text-ink-faint">{entry.client}</span>
          {!entry.ok && entry.error_code && (
            <span className="mt-0.5 block text-[12px] text-danger">
              {t(`errors.${entry.error_code}`, { defaultValue: entry.error_code })}
            </span>
          )}
        </span>
        {entry.ok ? (
          <Check size={14} className="text-mask" aria-label={t('agent.done')} />
        ) : (
          <CircleAlert size={14} className="text-danger" aria-label={t('agent.failed')} />
        )}
      </button>
      {open && (
        <pre className="mx-4 mb-2 overflow-x-auto rounded-md bg-raised p-2 font-mono text-[11px] text-ink-soft">
          {JSON.stringify(entry.params, null, 2)}
        </pre>
      )}
    </li>
  );
}

/** Slides in from the right: who is connected and every agent call. */
export function AgentPanel({
  open,
  onClose,
  onRevert,
}: {
  open: boolean;
  onClose(): void;
  onRevert(): void;
}) {
  const { t } = useTranslation();
  const recent = useAgent((s) => s.recent);
  const status = useAgent((s) => s.status);
  const clients = status?.clients ?? [];
  const [expanded, setExpanded] = useState<string | null>(null);
  if (!open) return null;

  const newestFirst = recent.map((e, i) => ({ e, key: `${e.at_ms}-${i}` })).reverse();

  return (
    <aside
      data-testid="agent-panel"
      aria-label={t('agent.panelTitle')}
      className="fixed bottom-7 right-0 top-12 z-30 flex w-96 flex-col border-l border-line bg-surface shadow-xl"
    >
      <div className="flex items-center justify-between border-b border-line py-2 pl-4 pr-2">
        <h2 className="text-[14px] font-semibold">{t('agent.panelTitle')}</h2>
        <IconButton label={t('actions.close')} icon={<X size={16} />} onClick={onClose} />
      </div>
      <section data-testid="agent-clients" className="border-b border-line px-4 py-2.5">
        <h3 className="mb-1.5 text-[12px] text-ink-faint">{t('agent.clients')}</h3>
        {clients.length === 0 ? (
          <p className="text-[13px] text-ink-soft">{t('agent.noClients')}</p>
        ) : (
          <ul className="flex flex-wrap gap-1.5">
            {clients.map((c) => (
              <li
                key={c.client}
                className={`flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-[12px] ${
                  c.connected ? 'border-mask/50 text-ink' : 'border-line text-ink-faint'
                }`}
              >
                <span
                  className={`size-1.5 rounded-full ${c.connected ? 'bg-mask' : 'bg-ink-faint'}`}
                />
                {c.client}
              </li>
            ))}
          </ul>
        )}
      </section>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {newestFirst.length === 0 ? (
          <p className="px-4 py-6 text-center text-[13px] text-ink-soft">{t('agent.noCalls')}</p>
        ) : (
          <ul>
            {newestFirst.map(({ e, key }) => (
              <Call
                key={key}
                entry={e}
                open={expanded === key}
                onToggle={() => setExpanded(expanded === key ? null : key)}
              />
            ))}
          </ul>
        )}
      </div>
      <div className="border-t border-line bg-raised p-3">
        <Button
          data-testid="agent-revert"
          className="w-full"
          icon={<RotateCcw size={14} />}
          onClick={onRevert}
        >
          {t('agent.revertAll')}
        </Button>
      </div>
    </aside>
  );
}
