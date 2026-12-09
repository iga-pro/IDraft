import { browser, $, $$, expect } from '@wdio/globals';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';

const byId = (id: string) => $(`[data-testid="${id}"]`);

async function waitForText(id: string, expected: string) {
  await browser.waitUntil(
    async () => {
      const el = byId(id);
      return (await el.isExisting()) && (await el.getProperty('textContent')) === expected;
    },
    { timeoutMsg: `${id} text never became "${expected}"` },
  );
}

async function waitForState(state: string) {
  await browser.waitUntil(
    async () => (await byId('agent-indicator').getAttribute('data-state')) === state,
    { timeoutMsg: `agent indicator never became ${state}` },
  );
}

/** An MCP agent talking to the running window over Streamable HTTP. */
async function agent(): Promise<Client> {
  const url = process.env.IDRAFT_E2E_MCP_URL;
  const token = process.env.IDRAFT_E2E_MCP_TOKEN;
  if (!url || !token) throw new Error('wdio.conf.ts sets the MCP url and token');
  const client = new Client({ name: 'e2e-agent', version: '1' });
  await client.connect(
    new StreamableHTTPClientTransport(new URL(url), {
      requestInit: { headers: { Authorization: `Bearer ${token}` } },
    }),
  );
  return client;
}

type ToolResult = { isError?: boolean; structuredContent?: { code?: string } };

async function call(client: Client, name: string, args: Record<string, unknown> = {}) {
  return (await client.callTool({ name, arguments: args })) as ToolResult;
}

describe('AI agent over MCP', () => {
  let client: Client;

  before(async () => {
    // The smoke spec ran first, so the first-run notice is already acknowledged.
    await byId('agent-indicator').waitForExist();
    await waitForState('idle');
    client = await agent();
  });

  after(async () => {
    await client?.close();
  });

  it('agent edits appear in the window live', async () => {
    expect((await call(client, 'project_new', { name: 'Board' })).isError).not.toBe(true);
    await waitForText('project-name', 'Board');
    expect((await call(client, 'project_set_name', { name: 'Agent board' })).isError).not.toBe(
      true,
    );
    await waitForText('project-name', 'Agent board');
    await waitForState('connected');
    await expect(byId('agent-indicator')).toHaveText(expect.stringContaining('e2e-agent'));
  });

  it('the agent panel lists the calls and undoes the agent’s changes', async () => {
    await byId('agent-indicator').click();
    await byId('agent-panel').waitForDisplayed();
    const tools = await $$('[data-testid="agent-call"]').map((c) => c.getAttribute('data-tool'));
    expect(tools).toEqual(['project_set_name', 'project_new']);
    await byId('agent-revert').click();
    await waitForText('project-name', 'Board');
    // The revert is one ordinary step: undo brings the agent's name back.
    await byId('undo').click();
    await waitForText('project-name', 'Agent board');
  });

  it('the person can abort a step an agent left open', async () => {
    expect((await call(client, 'begin_transaction', { label: 'Long step' })).isError).not.toBe(
      true,
    );
    await byId('busy-banner').waitForDisplayed();
    await waitForState('working');
    await byId('busy-banner').$('button').click();
    await byId('busy-banner').waitForExist({ reverse: true });
    const next = await call(client, 'project_set_name', { name: 'Too late' });
    expect(next.isError).toBe(true);
    expect(next.structuredContent?.code).toBe('transaction_aborted');
  });
});
