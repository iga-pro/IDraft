import { describe, expect, it } from 'vitest';
import { saveStateOf } from './saveState';

describe('save state in the status bar', () => {
  it('a project with no file is never shown as saved', () => {
    // A new or freshly imported project has nothing on disk yet.
    expect(saveStateOf({ dirty: false, path: null })).toBe('noFile');
    expect(saveStateOf({ dirty: true, path: null })).toBe('notSavedYet');
  });

  it('a project with a file is saved or has unsaved changes', () => {
    expect(saveStateOf({ dirty: false, path: '/a.idraft' })).toBe('saved');
    expect(saveStateOf({ dirty: true, path: '/a.idraft' })).toBe('unsaved');
  });
});
