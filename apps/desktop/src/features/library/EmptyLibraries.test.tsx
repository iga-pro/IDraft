import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { EmptyLibraries, KICAD_LICENSE_URL } from './EmptyLibraries';

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('EmptyLibraries', () => {
  it('empty_state_offers_download_install_and_folder', () => {
    const on = { onInstall: vi.fn(), onUseKicad: vi.fn(), onAddFolder: vi.fn() };
    render(<EmptyLibraries detected={[]} busy={false} {...on} />);
    expect(screen.getByTestId('empty-libraries').textContent).toContain('No libraries yet');
    expect(screen.queryByTestId('use-kicad')).toBeNull();
    fireEvent.click(screen.getByTestId('install-official'));
    expect(on.onInstall).toHaveBeenCalled();
    fireEvent.click(screen.getByTestId('add-folder'));
    expect(on.onAddFolder).toHaveBeenCalled();
    expect(screen.getByTestId('kicad-license').getAttribute('href')).toBe(KICAD_LICENSE_URL);
    cleanup();

    render(<EmptyLibraries detected={['/usr/share/kicad']} busy={false} {...on} />);
    fireEvent.click(screen.getByTestId('use-kicad'));
    expect(on.onUseKicad).toHaveBeenCalledWith('/usr/share/kicad');
    expect(screen.getByTestId('use-kicad').textContent).toContain('/usr/share/kicad');
  });

  it('disables the buttons while a job runs', () => {
    render(
      <EmptyLibraries
        detected={[]}
        busy
        onInstall={() => {}}
        onUseKicad={() => {}}
        onAddFolder={() => {}}
      />,
    );
    expect(screen.getByTestId('install-official').hasAttribute('disabled')).toBe(true);
  });
});
