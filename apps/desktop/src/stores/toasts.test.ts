import { beforeEach, describe, expect, it } from 'vitest';
import { pushToast, useToasts } from './toasts';

describe('pushToast', () => {
  beforeEach(() => useToasts.setState({ toasts: [] }));

  it('shows a repeated message once while it is on screen', () => {
    const t = { kind: 'error' as const, key: 'schematic.redrawFailed', detail: 'busy' };
    const first = pushToast(t, 0);
    const second = pushToast(t, 0);
    expect(second).toBe(first);
    expect(useToasts.getState().toasts).toHaveLength(1);
  });

  it('shows different messages separately', () => {
    pushToast({ kind: 'error', key: 'schematic.redrawFailed', detail: 'a' }, 0);
    pushToast({ kind: 'error', key: 'schematic.redrawFailed', detail: 'b' }, 0);
    expect(useToasts.getState().toasts).toHaveLength(2);
  });
});
