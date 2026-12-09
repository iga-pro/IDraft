import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { Copy, Eye, EyeOff, KeyRound } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, IconButton } from '../../components/Button';
import { mcpNewToken, mcpSet, mcpStatus, type McpStatus } from '../../lib/ipc';
import { agentStore } from '../../stores/agent';

export interface AgentsApi {
  status(): Promise<McpStatus>;
  set(enabled: boolean, port: number): Promise<McpStatus>;
  newToken(): Promise<McpStatus>;
  copy(text: string): Promise<void>;
}

const defaultApi: AgentsApi = {
  status: mcpStatus,
  set: mcpSet,
  newToken: mcpNewToken,
  copy: writeText,
};

const MIN_PORT = 1024;
const MAX_PORT = 65535;

function validPort(text: string): number | null {
  if (!/^\d+$/.test(text)) return null;
  const n = Number(text);
  return n >= MIN_PORT && n <= MAX_PORT ? n : null;
}

/** Settings → "AI agents": MCP on/off, port and token. */
export function AgentsSection({ api = defaultApi }: { api?: AgentsApi }) {
  const { t } = useTranslation();
  const [status, setStatus] = useState<McpStatus | null>(null);
  const [port, setPort] = useState('');
  const [showToken, setShowToken] = useState(false);
  const [confirmNew, setConfirmNew] = useState(false);
  const [busy, setBusy] = useState(false);

  const apply = (s: McpStatus) => {
    setStatus(s);
    setPort(String(s.port));
    // Keep the status bar in step.
    agentStore().getState().setStatus(s);
  };

  useEffect(() => {
    let live = true;
    void api.status().then((s) => {
      if (!live) return;
      setStatus(s);
      setPort(String(s.port));
    });
    return () => {
      live = false;
    };
  }, [api]);

  if (!status) return null;

  const run = async (f: () => Promise<McpStatus>) => {
    setBusy(true);
    try {
      apply(await f());
    } finally {
      setBusy(false);
    }
  };

  const newPort = validPort(port);
  const statusText = !status.enabled
    ? t('settings.agents.statusOff')
    : status.error === 'port_in_use'
      ? t('settings.agents.statusPortInUse', { port: status.port })
      : status.error || !status.running
        ? t('settings.agents.statusError')
        : t('settings.agents.statusRunning', { port: status.port });

  return (
    <fieldset className="space-y-3">
      <legend className="mb-2 text-[13px] font-medium text-ink-soft">
        {t('settings.agents.title')}
      </legend>
      <label className="flex cursor-pointer items-start gap-2.5">
        <input
          type="checkbox"
          data-testid="agents-enabled"
          checked={status.enabled}
          disabled={busy}
          onChange={(e) => void run(() => api.set(e.target.checked, status.port))}
          className="mt-0.5 accent-[var(--color-mask)]"
        />
        <span>
          {t('settings.agents.enabled')}
          <span className="block text-[12px] text-ink-faint">
            {t('settings.agents.enabledHint')}
          </span>
        </span>
      </label>
      <p
        data-testid="agents-status"
        className={`text-[13px] ${status.error ? 'text-danger' : 'text-ink-soft'}`}
      >
        {statusText}
      </p>
      <div className="flex items-center gap-2">
        <label htmlFor="agents-port" className="text-[13px] text-ink-soft">
          {t('settings.agents.port')}
        </label>
        <input
          id="agents-port"
          data-testid="agents-port"
          inputMode="numeric"
          value={port}
          onChange={(e) => setPort(e.target.value.trim())}
          aria-invalid={newPort === null}
          className={`h-8 w-24 rounded-md border bg-surface px-2 font-mono text-[13px] text-ink outline-none focus:border-gold ${
            newPort === null ? 'border-danger' : 'border-line'
          }`}
        />
        <Button
          data-testid="agents-port-apply"
          size="sm"
          disabled={busy || newPort === null || newPort === status.port}
          onClick={() => newPort !== null && void run(() => api.set(status.enabled, newPort))}
        >
          {t('settings.agents.apply')}
        </Button>
        {newPort === null && (
          <span className="text-[12px] text-danger">
            {t('settings.agents.portRange', { min: MIN_PORT, max: MAX_PORT })}
          </span>
        )}
      </div>
      <div className="flex items-center gap-1.5">
        <span className="text-[13px] text-ink-soft">{t('settings.agents.token')}</span>
        <code
          data-testid="agents-token"
          className="min-w-0 flex-1 truncate rounded-md bg-raised px-2 py-1 font-mono text-[12px] text-ink select-text"
        >
          {showToken ? status.token : '•'.repeat(16)}
        </code>
        <IconButton
          data-testid="agents-token-show"
          label={showToken ? t('settings.agents.hideToken') : t('settings.agents.showToken')}
          icon={showToken ? <EyeOff size={15} /> : <Eye size={15} />}
          onClick={() => setShowToken((v) => !v)}
        />
        <IconButton
          data-testid="agents-token-copy"
          label={t('settings.agents.copyToken')}
          icon={<Copy size={15} />}
          onClick={() => void api.copy(status.token)}
        />
        <IconButton
          data-testid="agents-token-new"
          label={t('settings.agents.newToken')}
          icon={<KeyRound size={15} />}
          onClick={() => setConfirmNew(true)}
        />
      </div>
      {confirmNew && (
        <div
          data-testid="agents-token-warning"
          className="rounded-lg border border-gold/60 p-3 text-[13px]"
        >
          <p>{t('settings.agents.newTokenWarning')}</p>
          <div className="mt-2.5 flex justify-end gap-2">
            <Button size="sm" variant="ghost" onClick={() => setConfirmNew(false)}>
              {t('actions.cancel')}
            </Button>
            <Button
              data-testid="agents-token-new-yes"
              size="sm"
              variant="danger"
              disabled={busy}
              onClick={() => {
                setConfirmNew(false);
                void run(api.newToken);
              }}
            >
              {t('settings.agents.newTokenYes')}
            </Button>
          </div>
        </div>
      )}
    </fieldset>
  );
}
