import { describe, expect, it } from 'vitest';
import en from './locales/en.json';
import ru from './locales/ru.json';
import zh from './locales/zh-CN.json';
import { ERROR_CODES } from '../lib/ipc';
import { ERC_RULES } from '../features/schematic/ercRules';

type Tree = { [k: string]: string | Tree };

function flatten(t: Tree, prefix = ''): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(t)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (typeof v === 'string') out[key] = v;
    else Object.assign(out, flatten(v, key));
  }
  return out;
}

const locales: Record<string, Record<string, string>> = {
  en: flatten(en as Tree),
  ru: flatten(ru as Tree),
  'zh-CN': flatten(zh as Tree),
};
const placeholders = (s: string) => [...s.matchAll(/\{\{\s*(\w+)\s*\}\}/g)].map((m) => m[1]).sort();

describe('translations', () => {
  it('all locales have identical key sets', () => {
    const reference = Object.keys(locales.en).sort();
    for (const [lang, strings] of Object.entries(locales)) {
      const keys = Object.keys(strings).sort();
      const missing = reference.filter((k) => !(k in strings));
      const extra = keys.filter((k) => !(k in locales.en));
      expect({ lang, missing, extra }).toEqual({ lang, missing: [], extra: [] });
    }
  });

  it('has no empty strings', () => {
    for (const [lang, strings] of Object.entries(locales)) {
      const empty = Object.entries(strings)
        .filter(([, v]) => v.trim() === '')
        .map(([k]) => k);
      expect({ lang, empty }).toEqual({ lang, empty: [] });
    }
  });

  it('interpolation placeholders match across locales', () => {
    for (const [key, value] of Object.entries(locales.en)) {
      for (const lang of ['ru', 'zh-CN']) {
        expect({ key, lang, p: placeholders(locales[lang][key] ?? '') }).toEqual({
          key,
          lang,
          p: placeholders(value),
        });
      }
    }
  });
});

describe('error messages', () => {
  it('every error code has a translated message', () => {
    const missing = ERROR_CODES.filter((c) => !(`errors.${c}` in locales.en));
    expect(missing).toEqual([]);
  });
});

describe('ERC rules', () => {
  it('every_rule_has_three_language_texts', () => {
    const missing: string[] = [];
    for (const rule of ERC_RULES) {
      for (const part of ['title', 'why', 'fix']) {
        for (const [lang, strings] of Object.entries(locales)) {
          if (!strings[`erc.${rule}.${part}`]?.trim()) missing.push(`${lang}: erc.${rule}.${part}`);
        }
      }
    }
    expect(ERC_RULES).toHaveLength(12);
    expect(missing).toEqual([]);
  });
});
