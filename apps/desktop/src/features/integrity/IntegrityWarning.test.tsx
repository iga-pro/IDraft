import { act, cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { IntegrityWarning } from './IntegrityWarning';

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));

beforeAll(() => initI18n('en'));
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('IntegrityWarning', () => {
  it('unlocks the close button exactly 7 s after it appears, even if mounted later', () => {
    vi.useFakeTimers();
    // The app has been running for a while before the check reports a mismatch.
    vi.advanceTimersByTime(30_000);
    render(<IntegrityWarning onClose={() => {}} />);
    const button = screen.getByTestId('integrity-close') as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    expect(button.textContent).toBe('Close (7)');
    act(() => vi.advanceTimersByTime(6999));
    expect(button.disabled).toBe(true);
    act(() => vi.advanceTimersByTime(1));
    expect(button.disabled).toBe(false);
  });

  it('shows both official links', () => {
    render(<IntegrityWarning onClose={() => {}} />);
    const links = screen.getAllByRole('link').map((a) => a.getAttribute('href'));
    expect(links).toEqual(['https://iga-pro.ru/idraft', 'https://github.com/iga-pro/IDraft']);
  });
});
