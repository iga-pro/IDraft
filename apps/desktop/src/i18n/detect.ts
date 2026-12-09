export type Language = 'en' | 'ru' | 'zh-CN';
export const LANGUAGES: readonly Language[] = ['en', 'ru', 'zh-CN'];

function match(tag: string): Language | null {
  const parts = tag.toLowerCase().split(/[-_]/);
  if (parts[0] === 'ru') return 'ru';
  if (parts[0] === 'en') return 'en';
  if (parts[0] === 'zh') {
    // Simplified Chinese only: zh, zh-CN, zh-SG, zh-Hans-*
    const rest = parts.slice(1);
    if (rest.length === 0 || rest.includes('hans') || rest.includes('cn') || rest.includes('sg')) {
      return rest.includes('hant') ? null : 'zh-CN';
    }
  }
  return null;
}

/** First supported language from the system's preference list, else English. */
export function detectLanguage(navLangs: readonly string[]): Language {
  for (const tag of navLangs) {
    const lang = match(tag);
    if (lang) return lang;
  }
  return 'en';
}

export function isLanguage(v: unknown): v is Language {
  return typeof v === 'string' && (LANGUAGES as readonly string[]).includes(v);
}
