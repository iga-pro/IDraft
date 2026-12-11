import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { Welcome } from './Welcome';

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
vi.mock('@tauri-apps/plugin-clipboard-manager', () => ({ writeText: vi.fn() }));

beforeAll(() => initI18n('en'));
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('Welcome', () => {
  it('asks for a donation after the official-sources notice, closable after 2 s', () => {
    vi.useFakeTimers();
    const onAcknowledge = vi.fn();
    render(<Welcome acknowledged={false} sourcesOpen={false} onAcknowledge={onAcknowledge} />);
    expect(screen.queryByTestId('donate-dialog')).toBeNull();

    fireEvent.click(screen.getByTestId('first-run-ack'));
    expect(onAcknowledge).toHaveBeenCalledOnce();
    const close = screen.getByTestId('donate-close') as HTMLButtonElement;
    expect(close.disabled).toBe(true);
    expect(close.textContent).toBe('Close (2)');
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByTestId('donate-dialog')).not.toBeNull();

    act(() => vi.advanceTimersByTime(1999));
    expect(close.disabled).toBe(true);
    act(() => vi.advanceTimersByTime(1));
    expect(close.disabled).toBe(false);
    fireEvent.click(close);
    expect(screen.queryByTestId('donate-dialog')).toBeNull();
  });

  it('does not ask again when the notice is reopened from Help', () => {
    render(<Welcome acknowledged sourcesOpen onAcknowledge={() => {}} />);
    fireEvent.click(screen.getByTestId('first-run-ack'));
    expect(screen.queryByTestId('donate-dialog')).toBeNull();
  });
});
