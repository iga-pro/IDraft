import { describe, expect, it } from 'vitest';
import type { EngineState } from '../../lib/ipc';
import { needsDiscardConfirm } from './unsavedGuard';

const base: EngineState = {
  project: null,
  can_undo: false,
  can_redo: false,
  undo_label: null,
  redo_label: null,
  transaction_open: false,
  transaction_owner: null,
  undo_origin: null,
  redo_origin: null,
};
const project = (dirty: boolean) => ({
  ...base,
  project: { id: 'p', name: 'Board', path: null, dirty, format_version: 1 },
});

describe('needsDiscardConfirm', () => {
  it('is false without a state or project', () => {
    expect(needsDiscardConfirm(null)).toBe(false);
    expect(needsDiscardConfirm(base)).toBe(false);
  });
  it('is false for a clean project', () => {
    expect(needsDiscardConfirm(project(false))).toBe(false);
  });
  it('is true for a dirty project', () => {
    expect(needsDiscardConfirm(project(true))).toBe(true);
  });
});
