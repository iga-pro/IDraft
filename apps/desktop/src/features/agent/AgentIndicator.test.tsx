import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { AgentIndicatorView } from './AgentIndicator';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('AgentIndicatorView', () => {
  it('names each state', () => {
    const cases = [
      [{ state: 'off' }, 'AI agents are off'],
      [{ state: 'port_in_use', port: 7777 }, 'MCP: port 7777 is in use'],
      [{ state: 'error' }, 'MCP could not start'],
      [{ state: 'idle' }, 'No agent connected'],
      [{ state: 'connected', client: 'cursor' }, 'Connected: cursor'],
      [{ state: 'working', client: 'cursor' }, 'cursor is working…'],
    ] as const;
    for (const [view, text] of cases) {
      const { unmount } = render(
        <AgentIndicatorView view={view} onOpenPanel={vi.fn()} onOpenSettings={vi.fn()} />,
      );
      expect(screen.getByTestId('agent-indicator').textContent).toBe(text);
      expect(screen.getByTestId('agent-indicator').dataset.state).toBe(view.state);
      unmount();
    }
  });

  it('opens settings for a busy port and the panel otherwise', () => {
    const panel = vi.fn();
    const settings = vi.fn();
    const { rerender } = render(
      <AgentIndicatorView
        view={{ state: 'port_in_use', port: 1 }}
        onOpenPanel={panel}
        onOpenSettings={settings}
      />,
    );
    fireEvent.click(screen.getByTestId('agent-indicator'));
    expect(settings).toHaveBeenCalledTimes(1);
    rerender(
      <AgentIndicatorView view={{ state: 'idle' }} onOpenPanel={panel} onOpenSettings={settings} />,
    );
    fireEvent.click(screen.getByTestId('agent-indicator'));
    expect(panel).toHaveBeenCalledTimes(1);
  });
});
