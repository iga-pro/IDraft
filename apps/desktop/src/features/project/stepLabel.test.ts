import { beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { stepLabel } from './useProjectActions';

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));

beforeAll(() => initI18n('en'));

describe('stepLabel', () => {
  it('names the agent client for agent steps', () => {
    expect(stepLabel('project_set_name')).toBe('Rename project');
    expect(stepLabel('project_set_name', { kind: 'human' })).toBe('Rename project');
    expect(stepLabel('project_set_name', { kind: 'agent', session: 'claude-code' })).toBe(
      'Agent (claude-code): Rename project',
    );
    expect(stepLabel('my group', { kind: 'agent', session: 'cursor' })).toBe(
      'Agent (cursor): my group',
    );
  });
});
