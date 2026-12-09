export type ThemePref = 'light' | 'dark' | 'system';
export type Theme = 'light' | 'dark';
export const THEME_PREFS: readonly ThemePref[] = ['system', 'light', 'dark'];

export function resolveTheme(pref: ThemePref, systemDark: boolean): Theme {
  if (pref === 'system') return systemDark ? 'dark' : 'light';
  return pref;
}

export function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme;
}

export function isThemePref(v: unknown): v is ThemePref {
  return typeof v === 'string' && (THEME_PREFS as readonly string[]).includes(v);
}

/** Applies the preference now and follows the system while it is `system`. */
export function watchTheme(pref: ThemePref): () => void {
  const mq = window.matchMedia('(prefers-color-scheme: dark)');
  const update = () => applyTheme(resolveTheme(pref, mq.matches));
  update();
  mq.addEventListener('change', update);
  return () => mq.removeEventListener('change', update);
}
