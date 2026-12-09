import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import type { McpStatus } from '../../lib/ipc';
import { AgentsSection, type AgentsApi } from './AgentsSection';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

const status = (over: Partial<McpStatus> = {}): McpStatus => ({
  enabled: true,
  port: 7777,
  running: true,
  error: null,
  token: 'secret-token-123',
  clients: [],
  recent: [],
  ...over,
});

function api(over: Partial<AgentsApi> = {}): AgentsApi {
  return {
    status: vi.fn(async () => status()),
    set: vi.fn(async (enabled: boolean, port: number) => status({ enabled, port })),
    newToken: vi.fn(async () => status({ token: 'fresh-token' })),
    copy: vi.fn(async () => {}),
    ...over,
  };
}

async function show(a: AgentsApi) {
  render(<AgentsSection api={a} />);
  await screen.findByTestId('agents-status');
}

describe('AgentsSection', () => {
  it('hides the token until asked', async () => {
    await show(api());
    expect(document.body.textContent).not.toContain('secret-token-123');
    fireEvent.click(screen.getByTestId('agents-token-show'));
    expect(screen.getByTestId('agents-token').textContent).toBe('secret-token-123');
  });

  it('copies the token', async () => {
    const a = api();
    await show(a);
    await act(async () => fireEvent.click(screen.getByTestId('agents-token-copy')));
    expect(a.copy).toHaveBeenCalledWith('secret-token-123');
  });

  it('changing the port restarts the server there', async () => {
    const a = api();
    await show(a);
    expect(screen.getByTestId('agents-status').textContent).toContain('127.0.0.1:7777');
    fireEvent.change(screen.getByTestId('agents-port'), { target: { value: '8123' } });
    await act(async () => fireEvent.click(screen.getByTestId('agents-port-apply')));
    expect(a.set).toHaveBeenCalledWith(true, 8123);
    expect(screen.getByTestId('agents-status').textContent).toContain('127.0.0.1:8123');
  });

  it('refuses a port outside 1024–65535', async () => {
    const a = api();
    await show(a);
    fireEvent.change(screen.getByTestId('agents-port'), { target: { value: '80' } });
    expect((screen.getByTestId('agents-port-apply') as HTMLButtonElement).disabled).toBe(true);
    expect(a.set).not.toHaveBeenCalled();
  });

  it('turns MCP off and on', async () => {
    const a = api();
    await show(a);
    await act(async () => fireEvent.click(screen.getByTestId('agents-enabled')));
    expect(a.set).toHaveBeenCalledWith(false, 7777);
  });

  it('explains a busy port', async () => {
    await show(api({ status: async () => status({ running: false, error: 'port_in_use' }) }));
    expect(screen.getByTestId('agents-status').textContent).toContain(
      'Port 7777 is used by another program',
    );
  });

  it('warns that agents must reconnect before making a new token', async () => {
    const a = api();
    await show(a);
    fireEvent.click(screen.getByTestId('agents-token-new'));
    expect(a.newToken).not.toHaveBeenCalled();
    expect(screen.getByTestId('agents-token-warning').textContent).toContain('disconnected');
    await act(async () => fireEvent.click(screen.getByTestId('agents-token-new-yes')));
    expect(a.newToken).toHaveBeenCalled();
    fireEvent.click(screen.getByTestId('agents-token-show'));
    expect(screen.getByTestId('agents-token').textContent).toBe('fresh-token');
  });
});
