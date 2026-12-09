import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { CommandPalette } from './CommandPalette';

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('../../lib/ipc', async (orig) => ({
  ...(await orig<typeof import('../../lib/ipc')>()),
  listCommands: vi.fn(async () => []),
}));

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('CommandPalette', () => {
  it('lists window actions with the commands and runs them', async () => {
    const run = vi.fn();
    const onClose = vi.fn();
    await act(async () => {
      render(
        <CommandPalette
          open
          onClose={onClose}
          uiActions={[{ id: 'ui.connect_ai', title: 'Connect an AI agent', description: 'x', run }]}
        />,
      );
    });
    fireEvent.change(screen.getByTestId('palette-input'), { target: { value: 'connect' } });
    await act(async () => fireEvent.click(screen.getByTestId('palette-item-ui.connect_ai')));
    expect(onClose).toHaveBeenCalled();
    expect(run).toHaveBeenCalled();
  });
});
