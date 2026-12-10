import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { cssTokens, SCH_THEMES, toCss } from './theme';

type RustTheme = { background: number[]; body_background: number[]; colors: [string, number[]][] };
const golden = JSON.parse(
  readFileSync(
    resolve(__dirname, '../../../../../crates/idraft-render/tests/golden/themes.json'),
    'utf8',
  ),
) as Record<'light' | 'dark', RustTheme>;

describe('schematic theme', () => {
  it('theme_tokens_match_rust', () => {
    for (const name of ['light', 'dark'] as const) {
      const rust = golden[name];
      const ui = SCH_THEMES[name];
      expect(ui.background).toEqual(rust.background);
      expect(ui.body_background).toEqual(rust.body_background);
      expect(Object.keys(ui.roles).sort()).toEqual(rust.colors.map(([r]) => r).sort());
      for (const [role, rgba] of rust.colors)
        expect(ui.roles[role as keyof typeof ui.roles], role).toEqual(rgba);
    }
  });

  it('css tokens', () => {
    expect(toCss([255, 0, 16, 255])).toBe('rgb(255 0 16 / 1)');
    const t = cssTokens('light');
    expect(t['--color-sch-wire']).toBe(toCss(SCH_THEMES.light.roles.wire));
    expect(t['--color-sch-background']).toBe(toCss(SCH_THEMES.light.background));
  });
});
