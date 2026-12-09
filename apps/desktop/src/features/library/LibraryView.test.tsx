import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import type { LibraryOverview } from '../../lib/ipc';
import { libraryStore } from '../../stores/library';
import { LibraryView } from './LibraryView';
import { footprintDetails, partHit, symbolDetails } from './testData';

const backend = vi.hoisted(() => ({ calls: [] as [string, object][], sources: 0 }));

vi.mock('../../lib/ipc', async (orig) => ({
  ...(await orig<typeof import('../../lib/ipc')>()),
  executeCommand: vi.fn(async (id: string, params: object) => {
    backend.calls.push([id, params]);
    switch (id) {
      case 'library_list':
        return {
          sources: Array.from({ length: backend.sources }, (_, i) => ({
            id: i + 1,
            kind: 'official',
            label: 'KiCad 10.0.8',
            path: null,
            version: '10.0.8',
            symbols: 1,
            footprints: 1,
            state: 'ready',
            update_available: null,
            license: null,
          })),
          jobs: [],
          detected_kicad: ['/usr/share/kicad'],
          models_dir: '/m',
        } satisfies LibraryOverview;
      case 'library_search':
        return {
          hits: [partHit],
          total: 1,
          query: { category: 'resistor', value: '10k', package: '0603', text: [] },
        };
      case 'library_get_symbol':
        return symbolDetails();
      case 'library_get_footprint':
        return footprintDetails;
      case 'library_add_folder':
      case 'library_install_official':
        return { job_id: 1 };
    }
    throw { code: 'unknown_command', message: id };
  }),
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => null) }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('LibraryView', () => {
  it('shows the empty state and uses a detected KiCad', async () => {
    backend.sources = 0;
    await act(async () => render(<LibraryView />));
    expect(screen.getByTestId('empty-libraries')).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByTestId('use-kicad')));
    expect(backend.calls).toContainEqual(['library_add_folder', { path: '/usr/share/kicad' }]);
  });

  it('searches, selects the first hit and shows its card', async () => {
    backend.sources = 1;
    await act(async () => libraryStore().getState().refresh());
    await act(async () => render(<LibraryView />));
    expect(screen.getByTestId('library-start')).toBeTruthy();
    const input = screen.getByTestId('library-search');
    await act(async () => {
      fireEvent.change(input, { target: { value: 'resistor 10k 0603' } });
      await new Promise((r) => setTimeout(r, 200));
    });
    expect(backend.calls).toContainEqual([
      'library_search',
      { query: 'resistor 10k 0603', limit: 100, offset: 0 },
    ]);
    expect(screen.getAllByTestId('result-row')).toHaveLength(1);
    expect(screen.getByTestId('card-value').textContent).toBe('10k');
    expect(screen.getByTestId('preview-footprint')).toBeTruthy();

    await act(async () => fireEvent.click(screen.getByTestId('kind-footprint')));
    const lastSearch = backend.calls.filter(([id]) => id === 'library_search').at(-1);
    expect(lastSearch?.[1]).toMatchObject({ kind: 'footprint', offset: 0 });
  });
});
