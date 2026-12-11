import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { DonateDialog } from './DonateDialog';

vi.mock('@tauri-apps/plugin-clipboard-manager', () => ({ writeText: vi.fn() }));

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('DonateDialog', () => {
  it('opened by the person closes at once', () => {
    render(<DonateDialog open onClose={() => {}} />);
    const close = screen.getByTestId('donate-close') as HTMLButtonElement;
    expect(close.disabled).toBe(false);
    expect(close.textContent).toBe('Close');
  });

  it('keeps every QR code hidden until one is picked, and shows one at a time', () => {
    render(<DonateDialog open onClose={() => {}} />);
    const qr = (id: string) => screen.getByTestId(`donate-qr-${id}`);
    const shown = () =>
      ['btc', 'eth', 'ton'].filter((id) => qr(id).getAttribute('aria-pressed') === 'true');
    expect(shown()).toEqual([]);
    fireEvent.click(qr('btc'));
    expect(shown()).toEqual(['btc']);
    fireEvent.click(qr('eth'));
    expect(shown()).toEqual(['eth']);
    fireEvent.click(qr('eth'));
    expect(shown()).toEqual([]);
  });
});
