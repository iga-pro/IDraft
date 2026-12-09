import { describe, expect, it } from 'vitest';
import { matchShortcut, type KeyLike } from './shortcuts';

const k = (key: string, mods: Partial<KeyLike> = {}): KeyLike => ({
  key,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  ...mods,
});

describe('matchShortcut', () => {
  it.each([
    [k('n', { ctrlKey: true }), 'new'],
    [k('o', { ctrlKey: true }), 'open'],
    [k('s', { ctrlKey: true }), 'save'],
    [k('S', { ctrlKey: true, shiftKey: true }), 'saveAs'],
    [k('z', { ctrlKey: true }), 'undo'],
    [k('Z', { ctrlKey: true, shiftKey: true }), 'redo'],
    [k('y', { ctrlKey: true }), 'redo'],
    [k('k', { ctrlKey: true }), 'palette'],
    [k('z', { metaKey: true }), 'undo'],
    [k('Я', { ctrlKey: true, code: 'KeyZ' }), 'undo'],
  ] as const)('%o → %s', (e, action) => {
    expect(matchShortcut(e)).toBe(action);
  });

  it.each([
    k('z'),
    k('z', { ctrlKey: true, altKey: true }),
    k('s', { shiftKey: true }),
    k('q', { ctrlKey: true }),
  ])('%o → null', (e) => {
    expect(matchShortcut(e)).toBeNull();
  });
});
