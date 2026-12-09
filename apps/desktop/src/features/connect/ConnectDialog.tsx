import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { Check, Copy, FilePlus2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import {
  connectInstall,
  connectSnippets,
  type ClientSettings,
  type ConnectError,
  type InstallReport,
  type McpClient,
} from '../../lib/ipc';

/** Product names; not translated. */
export const CLIENT_NAMES: Record<McpClient, string> = {
  claude_code: 'Claude Code',
  claude_desktop: 'Claude Desktop',
  cursor: 'Cursor',
  gemini_cli: 'Gemini CLI',
  codex_cli: 'Codex CLI',
};

export interface ConnectApi {
  snippets(): Promise<ClientSettings[]>;
  install(client: McpClient): Promise<InstallReport>;
  copy(text: string): Promise<void>;
}

const defaultApi: ConnectApi = {
  snippets: connectSnippets,
  install: connectInstall,
  copy: writeText,
};

type Result = { ok: true; report: InstallReport } | { ok: false; error: ConnectError };

function ClientTab({ s, api }: { s: ClientSettings; api: ConnectApi }) {
  const { t } = useTranslation();
  const name = CLIENT_NAMES[s.client];
  const [copied, setCopied] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [result, setResult] = useState<Result | null>(null);

  const copy = async () => {
    await api.copy(s.text);
    setCopied(true);
  };

  const install = async () => {
    setConfirming(false);
    try {
      setResult({ ok: true, report: await api.install(s.client) });
    } catch (e) {
      const error = (
        e && typeof e === 'object' && 'code' in e ? e : { code: 'io', message: String(e) }
      ) as ConnectError;
      setResult({ ok: false, error });
    }
  };

  return (
    <div className="space-y-3">
      <p className="text-[13px]">
        {s.kind === 'command' ? t('connect.runInTerminal') : t('connect.addToFile')}
        {s.target_file && (
          <code
            data-testid="connect-target"
            className="ml-1 font-mono text-[12px] text-ink break-all"
          >
            {s.target_file}
          </code>
        )}
      </p>
      <div className="relative">
        <pre
          data-testid="connect-snippet"
          className="max-h-56 overflow-auto rounded-lg border border-line bg-raised p-3 pr-28 font-mono text-[12px] leading-relaxed text-ink select-text whitespace-pre-wrap break-all"
        >
          {s.text}
        </pre>
        <Button
          data-testid="connect-copy"
          size="sm"
          className="absolute right-2 top-2"
          icon={copied ? <Check size={13} className="text-mask" /> : <Copy size={13} />}
          onClick={() => void copy()}
        >
          {copied ? t('connect.copied') : t('connect.copy')}
        </Button>
      </div>
      {s.installable && !confirming && (
        <Button
          data-testid="connect-install"
          variant="primary"
          size="sm"
          icon={<FilePlus2 size={14} />}
          onClick={() => {
            setResult(null);
            setConfirming(true);
          }}
        >
          {t('connect.install')}
        </Button>
      )}
      {confirming && (
        <div
          data-testid="connect-confirm"
          className="rounded-lg border border-gold/60 p-3 text-[13px]"
        >
          <p>{t('connect.confirm', { file: s.target_file, name })}</p>
          <div className="mt-2.5 flex justify-end gap-2">
            <Button size="sm" variant="ghost" onClick={() => setConfirming(false)}>
              {t('actions.cancel')}
            </Button>
            <Button
              data-testid="connect-confirm-yes"
              size="sm"
              variant="primary"
              onClick={() => void install()}
            >
              {t('connect.installYes')}
            </Button>
          </div>
        </div>
      )}
      {result && (
        <p
          data-testid="connect-result"
          role="status"
          className={`text-[13px] ${result.ok ? 'text-ink' : 'text-danger'}`}
        >
          {result.ok
            ? t(result.report.replaced ? 'connect.updated' : 'connect.added', { name })
            : t(`connect.errors.${result.error.code}`, { name })}
          {!result.ok && result.error.message && (
            <span className="mt-1 block font-mono text-[11px] text-ink-faint">
              {result.error.message}
            </span>
          )}
        </p>
      )}
      <p className="text-[13px] text-ink-soft">{t('connect.next', { name })}</p>
      {s.kind !== 'toml' && s.client !== 'claude_desktop' && (
        <p className="text-[12px] text-ink-faint">{t('connect.tokenNote')}</p>
      )}
    </div>
  );
}

/** "Connect AI": ready settings for every supported MCP client. */
export function ConnectDialog({
  open,
  onClose,
  api = defaultApi,
}: {
  open: boolean;
  onClose(): void;
  api?: ConnectApi;
}) {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<ClientSettings[] | null>(null);
  const [tab, setTab] = useState<McpClient>('claude_code');

  useEffect(() => {
    if (!open) return;
    let live = true;
    void api.snippets().then((s) => live && setSettings(s));
    return () => {
      live = false;
    };
  }, [open, api]);

  const current = settings?.find((s) => s.client === tab);

  return (
    <Dialog
      open={open}
      title={t('connect.title')}
      onClose={onClose}
      testId="connect-dialog"
      width="max-w-2xl"
      actions={
        <Button variant="primary" onClick={onClose}>
          {t('actions.close')}
        </Button>
      }
    >
      <p className="mb-3 text-[13px]">{t('connect.intro')}</p>
      <div role="tablist" className="mb-4 flex flex-wrap gap-1 border-b border-line">
        {(settings ?? []).map((s) => (
          <button
            key={s.client}
            type="button"
            role="tab"
            aria-selected={tab === s.client}
            data-testid={`connect-tab-${s.client}`}
            onClick={() => setTab(s.client)}
            className={`-mb-px border-b-2 px-3 py-2 text-[13px] ${
              tab === s.client
                ? 'border-mask font-medium text-ink'
                : 'border-transparent text-ink-soft hover:text-ink'
            }`}
          >
            {CLIENT_NAMES[s.client]}
          </button>
        ))}
      </div>
      {current && <ClientTab key={current.client} s={current} api={api} />}
    </Dialog>
  );
}
