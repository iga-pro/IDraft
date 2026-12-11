import { cleanup, render, screen } from '@testing-library/react';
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
});
