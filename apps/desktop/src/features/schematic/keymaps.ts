/**
 * Keyboard presets of the schematic editor. A key is written as
 * `Ctrl+Shift+Alt+K` (Cmd counts as Ctrl; letters upper-case).
 */

export const ACTIONS = [
  'move',
  'drag',
  'rotate',
  'mirror_x',
  'mirror_y',
  'delete',
  'wire',
  'bus',
  'bus_entry',
  'label',
  'global_label',
  'hier_label',
  'power',
  'no_connect',
  'junction',
  'text',
  'add_symbol',
  'sheet',
  'duplicate',
  'cancel',
  'posture',
] as const;

export type Action = (typeof ACTIONS)[number];
export type Preset = 'blender' | 'kicad';
export type Keymap = Readonly<Record<string, Action>>;

export const KEYMAPS: Readonly<Record<Preset, Keymap>> = {
  blender: {
    G: 'move',
    'Shift+G': 'drag',
    R: 'rotate',
    'Ctrl+M': 'mirror_x',
    'Ctrl+Shift+M': 'mirror_y',
    X: 'delete',
    Delete: 'delete',
    W: 'wire',
    B: 'bus',
    'Shift+B': 'bus_entry',
    L: 'label',
    'Shift+L': 'global_label',
    'Ctrl+Shift+L': 'hier_label',
    P: 'power',
    Q: 'no_connect',
    J: 'junction',
    T: 'text',
    A: 'add_symbol',
    S: 'sheet',
    'Ctrl+D': 'duplicate',
    Escape: 'cancel',
    '/': 'posture',
  },
  // KiCad 10 defaults.
  kicad: {
    M: 'move',
    G: 'drag',
    R: 'rotate',
    X: 'mirror_x',
    Y: 'mirror_y',
    Delete: 'delete',
    W: 'wire',
    B: 'bus',
    Z: 'bus_entry',
    L: 'label',
    'Ctrl+L': 'global_label',
    H: 'hier_label',
    P: 'power',
    Q: 'no_connect',
    J: 'junction',
    T: 'text',
    A: 'add_symbol',
    S: 'sheet',
    'Ctrl+D': 'duplicate',
    Escape: 'cancel',
    '/': 'posture',
  },
};

export interface KeyLike {
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

/** The key as the presets spell it. */
export function keyOf(ev: KeyLike): string {
  const mods: string[] = [];
  if (ev.ctrlKey || ev.metaKey) mods.push('Ctrl');
  if (ev.shiftKey) mods.push('Shift');
  if (ev.altKey) mods.push('Alt');
  const key = ev.key.length === 1 ? ev.key.toUpperCase() : ev.key;
  return [...mods, key].join('+');
}

/** The action a key press means in a preset, or `null`. */
export function actionFor(preset: Preset, ev: KeyLike): Action | null {
  return KEYMAPS[preset][keyOf(ev)] ?? null;
}
