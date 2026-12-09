import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import type { Origin } from '../../lib/ipc';
import { BusyBanner } from './BusyBanner';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('BusyBanner', () => {
  it('offers to abort when an agent owns the transaction', () => {
    const abort = vi.fn(async () => {});
    const owner: Origin = { kind: 'agent', session: 'claude-code' };
    render(<BusyBanner owner={owner} abort={abort} />);
    expect(screen.getByTestId('busy-banner').textContent).toContain('claude-code');
    fireEvent.click(screen.getByRole('button', { name: 'Abort' }));
    expect(abort).toHaveBeenCalled();
  });

  it('stays hidden for the person’s own transaction or none', () => {
    const { container, rerender } = render(
      <BusyBanner owner={{ kind: 'human' }} abort={vi.fn()} />,
    );
    expect(container.innerHTML).toBe('');
    rerender(<BusyBanner owner={null} abort={vi.fn()} />);
    expect(container.innerHTML).toBe('');
  });
});
