import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import type { ActivityEntry } from '../../lib/ipc';
import { agentStore } from '../../stores/agent';
import { AgentPanel } from './AgentPanel';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

const entry = (tool: string, at_ms: number, ok = true): ActivityEntry => ({
  at_ms,
  client: 'claude-code',
  tool,
  params: { name: 'Board' },
  ok,
  error_code: ok ? null : 'busy',
});

describe('AgentPanel', () => {
  it('renders before the MCP status is known', () => {
    agentStore().setState({ status: null, recent: [] });
    render(<AgentPanel open={false} onClose={() => {}} onRevert={() => {}} />);
    render(<AgentPanel open onClose={() => {}} onRevert={() => {}} />);
    expect(screen.getByTestId('agent-clients').textContent).toContain('No agent has connected');
  });

  it('lists recent calls newest first, with errors and params on click', () => {
    agentStore().setState({
      recent: [entry('project_new', 1000), entry('project_set_name', 2000, false)],
      status: {
        enabled: true,
        port: 7777,
        running: true,
        error: null,
        token: 't',
        clients: [{ client: 'claude-code', last_seen_ms: 2000, connected: true }],
        recent: [],
      },
    });
    render(<AgentPanel open onClose={() => {}} onRevert={() => {}} />);
    const rows = screen.getAllByTestId('agent-call');
    expect(rows.map((r) => r.dataset.tool)).toEqual(['project_set_name', 'project_new']);
    expect(rows[0].textContent).toContain('Rename project');
    expect(rows[0].textContent).toContain('Someone else is in the middle of a step');
    expect(screen.getByTestId('agent-clients').textContent).toContain('claude-code');
    expect(screen.queryByText(/"name": "Board"/)).toBeNull();
    fireEvent.click(rows[1]);
    expect(screen.getByText(/"name": "Board"/)).toBeTruthy();
  });

  it('offers to undo everything agents did', () => {
    const onRevert = vi.fn();
    render(<AgentPanel open onClose={() => {}} onRevert={onRevert} />);
    fireEvent.click(screen.getByTestId('agent-revert'));
    expect(onRevert).toHaveBeenCalled();
  });
});
