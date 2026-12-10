import { describe, expect, it } from 'vitest';
import { ACTIONS, actionFor, keyOf, KEYMAPS } from './keymaps';

const ev = (
  key: string,
  mods: Partial<Record<'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey', boolean>> = {},
) => ({
  key,
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  metaKey: false,
  ...mods,
});

describe('keymaps', () => {
  it('keymap_presets_cover_all_actions', () => {
    for (const [name, map] of Object.entries(KEYMAPS)) {
      const bound = new Set(Object.values(map));
      for (const action of ACTIONS) expect(bound.has(action), `${name}: ${action}`).toBe(true);
    }
  });

  it('blender and kicad defaults', () => {
    expect(actionFor('blender', ev('g'))).toBe('move');
    expect(actionFor('blender', ev('x'))).toBe('delete');
    expect(actionFor('blender', ev('Delete'))).toBe('delete');
    expect(actionFor('blender', ev('d', { ctrlKey: true }))).toBe('duplicate');
    expect(actionFor('blender', ev('/'))).toBe('posture');
    expect(actionFor('kicad', ev('m'))).toBe('move');
    expect(actionFor('kicad', ev('g'))).toBe('drag');
    expect(actionFor('kicad', ev('l', { ctrlKey: true }))).toBe('global_label');
    expect(actionFor('kicad', ev('Escape'))).toBe('cancel');
    // Shifted letters arrive upper-case; Cmd counts as Ctrl.
    expect(keyOf(ev('L', { shiftKey: true, metaKey: true }))).toBe('Ctrl+Shift+L');
    expect(actionFor('kicad', ev('q', { altKey: true }))).toBeNull();
  });
});
