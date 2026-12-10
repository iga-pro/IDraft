/** What the status bar says about saving. */
export type SaveState = 'saved' | 'unsaved' | 'notSavedYet' | 'noFile';

/**
 * A project without a file (new, or imported from KiCad) is never called
 * saved: with no changes it reads `noFile`, with changes `notSavedYet`.
 */
export function saveStateOf(p: { dirty: boolean; path: string | null }): SaveState {
  if (!p.path) return p.dirty ? 'notSavedYet' : 'noFile';
  return p.dirty ? 'unsaved' : 'saved';
}
