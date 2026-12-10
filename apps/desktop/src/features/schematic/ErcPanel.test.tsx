import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import type { ErcReport, Violation } from '../../lib/ipc';
import { schematicStore } from '../../stores/schematic';
import { ErcPanel } from './ErcPanel';

beforeAll(() => initI18n('en'));
beforeEach(() => schematicStore.setState({ violations: [] }));
afterEach(cleanup);

const v = (id: string, rule: string, level: Violation['level'], excluded = false): Violation => ({
  id,
  rule,
  level,
  sheet: 'S',
  at: [10, 20],
  objects: ['R1'],
  message: `${rule} message`,
  params: { ref: 'R1', pin: '2', count: '2', net: 'GND' },
  excluded,
});

const REPORT: ErcReport = {
  errors: 1,
  warnings: 1,
  violations: [
    v('a', 'missing_footprint', 'warning'),
    v('b', 'pin_not_connected', 'error'),
    v('c', 'duplicate_reference', 'error', true),
  ],
};

describe('ErcPanel', () => {
  it('erc_panel_groups_and_jumps', async () => {
    const execute = vi.fn(async (id: string) => (id === 'run_erc' ? REPORT : {}));
    const onJump = vi.fn();
    render(<ErcPanel execute={execute} onJump={onJump} />);
    fireEvent.click(screen.getByRole('button', { name: 'Check' }));
    await waitFor(() => expect(execute).toHaveBeenCalledWith('run_erc', {}));
    const errors = await screen.findByRole('group', { name: 'Errors (1)' });
    const warnings = screen.getByRole('group', { name: 'Warnings (1)' });
    const intended = screen.getByRole('group', { name: 'Intended (1)' });
    expect(within(errors).getByText('Pin not connected')).toBeTruthy();
    expect(within(warnings).getByText('No footprint')).toBeTruthy();
    expect(within(intended).getByText('Duplicate reference')).toBeTruthy();
    // The explanation is translated, with the violation's own values.
    expect(within(errors).getByText(/Pin 2 of R1 is not connected/)).toBeTruthy();
    fireEvent.click(within(errors).getByText('Pin not connected'));
    expect(onJump).toHaveBeenCalledWith(REPORT.violations[1]);
  });

  it('exclude_needs_comment', async () => {
    const execute = vi.fn(async (id: string) =>
      id === 'run_erc' || id === 'get_violations' ? REPORT : {},
    );
    render(<ErcPanel execute={execute} onJump={() => {}} />);
    fireEvent.click(screen.getByRole('button', { name: 'Check' }));
    const errors = await screen.findByRole('group', { name: 'Errors (1)' });
    // Opening a violation shows how to fix it and the «intended» choice.
    fireEvent.click(within(errors).getByText('Pin not connected'));
    expect(within(errors).getByText(/Wire the pin to its net/)).toBeTruthy();
    fireEvent.click(within(errors).getByRole('button', { name: 'Intended' }));
    const comment = screen.getByLabelText('Why this is intended');
    const confirm = screen.getByRole('button', { name: 'Mark as intended' }) as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);
    fireEvent.change(comment, { target: { value: '   ' } });
    expect(confirm.disabled).toBe(true);
    fireEvent.change(comment, { target: { value: 'Test point, left open' } });
    expect(confirm.disabled).toBe(false);
    fireEvent.click(confirm);
    await waitFor(() =>
      expect(execute).toHaveBeenCalledWith('erc_exclude', {
        id: 'b',
        comment: 'Test point, left open',
      }),
    );
    // The list is read again afterwards.
    await waitFor(() => expect(execute).toHaveBeenCalledWith('get_violations', {}));
  });

  it('honesty_text_shown', () => {
    render(<ErcPanel execute={vi.fn()} onJump={() => {}} />);
    expect(
      screen.getByText(
        'ERC checks connections, not what the circuit means: it will not catch a wrong value.',
      ),
    ).toBeTruthy();
  });
});
