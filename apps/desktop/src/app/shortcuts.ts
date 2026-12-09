export type ShortcutAction = 'new' | 'open' | 'save' | 'saveAs' | 'undo' | 'redo' | 'palette';

export interface KeyLike {
  key: string;
  code?: string;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}

/** Latin letter of the physical key, so shortcuts work in any keyboard layout. */
function letter(e: KeyLike): string {
  const m = e.code?.match(/^Key([A-Z])$/);
  return m ? m[1].toLowerCase() : e.key.toLowerCase();
}

/** Maps a key press to an app-wide shortcut (Ctrl on Windows/Linux, Cmd on macOS). */
export function matchShortcut(e: KeyLike): ShortcutAction | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  const l = letter(e);
  if (e.shiftKey) {
    if (l === 's') return 'saveAs';
    if (l === 'z') return 'redo';
    return null;
  }
  switch (l) {
    case 'n':
      return 'new';
    case 'o':
      return 'open';
    case 's':
      return 'save';
    case 'z':
      return 'undo';
    case 'y':
      return 'redo';
    case 'k':
      return 'palette';
    default:
      return null;
  }
}
