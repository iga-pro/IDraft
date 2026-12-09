import { Bot } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  indicatorState,
  useAgent,
  WORKING_MS,
  type IndicatorView,
  type LastCall,
} from '../../stores/agent';
import { useProject } from '../../stores/project';

const tone: Record<IndicatorView['state'], string> = {
  off: 'text-ink-faint',
  idle: 'text-ink-faint',
  connected: 'text-mask',
  working: 'text-gold',
  port_in_use: 'text-danger',
  error: 'text-danger',
};

export function AgentIndicatorView({
  view,
  onOpenPanel,
  onOpenSettings,
}: {
  view: IndicatorView;
  onOpenPanel(): void;
  onOpenSettings(): void;
}) {
  const { t } = useTranslation();
  const broken = view.state === 'port_in_use' || view.state === 'error';
  return (
    <button
      type="button"
      data-testid="agent-indicator"
      data-state={view.state}
      onClick={broken ? onOpenSettings : onOpenPanel}
      className={`flex items-center gap-1.5 rounded px-1.5 py-0.5 hover:bg-raised ${tone[view.state]}`}
    >
      <Bot
        size={13}
        aria-hidden
        className={view.state === 'working' ? 'motion-safe:animate-pulse' : undefined}
      />
      <span className={view.state === 'off' || view.state === 'idle' ? '' : 'text-ink-soft'}>
        {t(`agent.indicator.${view.state}`, view)}
      </span>
    </button>
  );
}

/** Status bar entry: what agents are doing right now. */
export function AgentIndicator(props: { onOpenPanel(): void; onOpenSettings(): void }) {
  const status = useAgent((s) => s.status);
  const lastCall = useAgent((s) => s.lastCall);
  const engine = useProject((s) => s.state);
  // The last call counts as "working" until its window ends.
  const [expired, setExpired] = useState<LastCall | null>(null);
  useEffect(() => {
    if (!lastCall) return;
    const left = Math.max(0, lastCall.at + WORKING_MS - Date.now());
    const timer = setTimeout(() => setExpired(lastCall), left + 10);
    return () => clearTimeout(timer);
  }, [lastCall]);
  const active = lastCall && lastCall !== expired ? lastCall : null;

  return (
    <AgentIndicatorView view={indicatorState(status, engine, active, active?.at ?? 0)} {...props} />
  );
}
