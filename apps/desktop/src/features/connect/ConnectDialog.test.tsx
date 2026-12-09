import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import type { ClientSettings } from '../../lib/ipc';
import { ConnectDialog, type ConnectApi } from './ConnectDialog';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

const SETTINGS: ClientSettings[] = [
  {
    client: 'claude_code',
    kind: 'command',
    text: 'claude mcp add --scope user --transport http idraft http://127.0.0.1:7777/mcp',
    target_file: null,
    installable: false,
  },
  {
    client: 'claude_desktop',
    kind: 'json',
    text: '{"mcpServers":{"idraft":{"command":"/opt/idraft-mcp"}}}',
    target_file: '/home/u/.config/Claude/claude_desktop_config.json',
    installable: true,
  },
  {
    client: 'cursor',
    kind: 'json',
    text: '{"mcpServers":{"idraft":{"url":"http://127.0.0.1:7777/mcp"}}}',
    target_file: '/home/u/.cursor/mcp.json',
    installable: true,
  },
  {
    client: 'gemini_cli',
    kind: 'json',
    text: '{"mcpServers":{"idraft":{"httpUrl":"x"}}}',
    target_file: '/home/u/.gemini/settings.json',
    installable: false,
  },
  {
    client: 'codex_cli',
    kind: 'toml',
    text: '[mcp_servers.idraft]\ncommand = "/opt/idraft-mcp"\n',
    target_file: '/home/u/.codex/config.toml',
    installable: false,
  },
];

function api(over: Partial<ConnectApi> = {}): ConnectApi {
  return {
    snippets: vi.fn(async () => SETTINGS),
    install: vi.fn(async (client) => ({
      file: SETTINGS.find((s) => s.client === client)!.target_file!,
      backup: null,
      replaced: false,
    })),
    copy: vi.fn(async () => {}),
    ...over,
  };
}

async function open(a: ConnectApi) {
  render(<ConnectDialog open onClose={() => {}} api={a} />);
  await screen.findByTestId('connect-snippet');
}

describe('ConnectDialog', () => {
  it('shows the settings of each client on its tab', async () => {
    await open(api());
    expect(screen.getByTestId('connect-snippet').textContent).toContain('claude mcp add');
    for (const s of SETTINGS) {
      fireEvent.click(screen.getByTestId(`connect-tab-${s.client}`));
      expect(screen.getByTestId('connect-snippet').textContent).toBe(s.text);
      if (s.target_file)
        expect(screen.getByTestId('connect-target').textContent).toBe(s.target_file);
    }
  });

  it('copies the settings to the clipboard', async () => {
    const a = api();
    await open(a);
    fireEvent.click(screen.getByTestId('connect-tab-codex_cli'));
    await act(async () => fireEvent.click(screen.getByTestId('connect-copy')));
    expect(a.copy).toHaveBeenCalledWith(SETTINGS[4].text);
    expect(screen.getByTestId('connect-copy').textContent).toBe('Copied');
  });

  it('installs only for Claude Desktop and Cursor, after asking', async () => {
    const a = api();
    await open(a);
    for (const c of ['claude_code', 'gemini_cli', 'codex_cli']) {
      fireEvent.click(screen.getByTestId(`connect-tab-${c}`));
      expect(screen.queryByTestId('connect-install')).toBeNull();
    }
    fireEvent.click(screen.getByTestId('connect-tab-cursor'));
    fireEvent.click(screen.getByTestId('connect-install'));
    expect(a.install).not.toHaveBeenCalled();
    expect(screen.getByTestId('connect-confirm').textContent).toContain('/home/u/.cursor/mcp.json');
    await act(async () => fireEvent.click(screen.getByTestId('connect-confirm-yes')));
    expect(a.install).toHaveBeenCalledWith('cursor');
    expect(screen.getByTestId('connect-result').textContent).toContain('Restart Cursor');
  });

  it('explains why installing failed', async () => {
    const a = api({
      install: vi.fn(async () => {
        throw { code: 'invalid_file', message: 'expected value at line 1' };
      }),
    });
    await open(a);
    fireEvent.click(screen.getByTestId('connect-tab-claude_desktop'));
    fireEvent.click(screen.getByTestId('connect-install'));
    await act(async () => fireEvent.click(screen.getByTestId('connect-confirm-yes')));
    const msg = screen.getByTestId('connect-result').textContent;
    expect(msg).toContain('is not valid JSON');
    expect(msg).toContain('expected value at line 1');
  });
});
