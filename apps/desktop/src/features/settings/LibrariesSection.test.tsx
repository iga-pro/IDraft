import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import type { LibraryOverview, SourceInfo } from '../../lib/ipc';
import { LibrariesSection } from './LibrariesSection';

const backend = vi.hoisted(() => ({
  calls: [] as [string, object][],
  overview: null as unknown,
}));

vi.mock('../../lib/ipc', async (orig) => ({
  ...(await orig<typeof import('../../lib/ipc')>()),
  executeCommand: vi.fn(async (id: string, params: object) => {
    backend.calls.push([id, params]);
    const ov = backend.overview as LibraryOverview;
    switch (id) {
      case 'library_list':
        return ov;
      case 'library_remove': {
        const sid = (params as { source_id: number }).source_id;
        backend.overview = { ...ov, sources: ov.sources.filter((s) => s.id !== sid) };
        return {};
      }
      case 'library_install_official':
      case 'library_add_folder':
      case 'library_refresh':
        return { job_id: 1 };
      case 'library_search':
        return {
          hits: [],
          total: 0,
          query: { category: null, value: null, package: null, text: [] },
        };
    }
    throw { code: 'unknown_command', message: id };
  }),
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => '/home/me/libs') }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));

beforeAll(() => initI18n('en'));
afterEach(cleanup);

const source = (over: Partial<SourceInfo>): SourceInfo => ({
  id: 1,
  kind: 'official',
  label: 'KiCad 10.0.8',
  path: null,
  version: '10.0.8',
  symbols: 22911,
  footprints: 15468,
  state: 'ready',
  update_available: null,
  license: null,
  ...over,
});

describe('LibrariesSection', () => {
  it('settings_lists_sources_and_removes', async () => {
    backend.overview = {
      sources: [
        source({ update_available: '10.0.9', license: 'CC-BY-SA 4.0 with the design exception' }),
        source({
          id: 2,
          kind: 'folder',
          label: 'mylibs',
          path: '/x/mylibs',
          version: null,
          symbols: 3,
          footprints: 0,
          state: 'missing',
        }),
      ],
      jobs: [],
      detected_kicad: [],
      models_dir: '/data/models',
    } satisfies LibraryOverview;
    render(<LibrariesSection />);
    const rows = await screen.findAllByTestId('source-row');
    expect(rows).toHaveLength(2);
    expect(rows[0].textContent).toContain('KiCad 10.0.8');
    expect(rows[0].textContent).toContain('22,911');
    expect(rows[1].textContent).toContain('/x/mylibs');
    expect(rows[1].textContent).toContain('Folder not found');
    expect(screen.getByTestId('library-license').textContent).toContain('design exception');
    expect(screen.getByTestId('models-dir').textContent).toContain('/data/models');

    // Remove asks once more, then removes and reloads the list.
    fireEvent.click(screen.getAllByTestId('source-remove')[1]);
    expect(backend.calls.some(([id]) => id === 'library_remove')).toBe(false);
    await act(async () => fireEvent.click(screen.getByTestId('source-remove-confirm')));
    expect(backend.calls).toContainEqual(['library_remove', { source_id: 2 }]);
    await waitFor(() => expect(screen.getAllByTestId('source-row')).toHaveLength(1));

    await act(async () => fireEvent.click(screen.getByTestId('source-update')));
    expect(backend.calls).toContainEqual(['library_install_official', { version: '10.0.9' }]);

    await act(async () => fireEvent.click(screen.getAllByTestId('source-refresh')[0]));
    expect(backend.calls).toContainEqual(['library_refresh', { source_id: 1 }]);

    await act(async () => fireEvent.click(screen.getByTestId('settings-add-folder')));
    expect(backend.calls).toContainEqual(['library_add_folder', { path: '/home/me/libs' }]);
    // The official libraries are installed: no download button.
    expect(screen.queryByTestId('settings-install-official')).toBeNull();
  });
});
