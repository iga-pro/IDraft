import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { initI18n } from '../../i18n';
import type { JobStatus } from '../../lib/ipc';
import { JobProgress } from './JobProgress';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

const job = (over: Partial<JobStatus>): JobStatus => ({
  id: 1,
  kind: 'install_official',
  state: 'running',
  progress: 0.62,
  message: null,
  symbols: 0,
  footprints: 0,
  skipped: [],
  error: null,
  ...over,
});

describe('JobProgress', () => {
  it('shows the running job and its percent', () => {
    render(<JobProgress jobs={[job({ state: 'done', id: 0 }), job({})]} />);
    const el = screen.getByTestId('library-job');
    expect(el.textContent).toContain('62');
    expect(el.textContent).toContain('Libraries');
  });

  it('shows nothing when no job is active', () => {
    render(<JobProgress jobs={[job({ state: 'done' }), job({ state: 'failed' })]} />);
    expect(screen.queryByTestId('library-job')).toBeNull();
  });

  it('counts queued jobs behind the running one', () => {
    render(<JobProgress jobs={[job({}), job({ id: 2, state: 'queued', kind: 'fetch_model' })]} />);
    expect(screen.getByTestId('library-job').textContent).toContain('+1');
  });
});
