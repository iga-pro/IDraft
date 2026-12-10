/**
 * Colours of the schematic scene; the same values as `Theme::light/dark`
 * in `idraft-render` (checked against its golden `themes.json`).
 */

import type { Role } from '../../lib/ipc';

export type Rgba = readonly [number, number, number, number];

export interface SchTheme {
  background: Rgba;
  body_background: Rgba;
  roles: Readonly<Record<Role, Rgba>>;
}

export const SCH_THEMES: Readonly<Record<'light' | 'dark', SchTheme>> = {
  light: {
    background: [248, 246, 240, 255],
    body_background: [255, 251, 230, 255],
    roles: {
      frame: [138, 75, 60, 255],
      sheet_box: [122, 62, 157, 255],
      body_fill: [255, 251, 230, 255],
      body: [132, 0, 0, 255],
      wire: [0, 122, 61, 255],
      bus: [0, 79, 163, 255],
      junction: [0, 122, 61, 255],
      no_connect: [31, 63, 191, 255],
      pin: [132, 0, 0, 255],
      pin_name: [0, 100, 100, 255],
      pin_number: [132, 0, 0, 255],
      field: [0, 100, 100, 255],
      label: [26, 26, 26, 255],
      global_label: [132, 0, 0, 255],
      hier_label: [132, 0, 0, 255],
      power: [132, 0, 0, 255],
      sheet_pin: [122, 62, 157, 255],
      text: [26, 26, 26, 255],
      erc_error: [208, 31, 31, 255],
      erc_warning: [217, 138, 0, 255],
      highlight: [255, 159, 28, 200],
    },
  },
  dark: {
    background: [22, 25, 29, 255],
    body_background: [36, 34, 28, 255],
    roles: {
      frame: [192, 122, 102, 255],
      sheet_box: [192, 140, 224, 255],
      body_fill: [36, 34, 28, 255],
      body: [224, 108, 92, 255],
      wire: [76, 209, 127, 255],
      bus: [92, 168, 255, 255],
      junction: [76, 209, 127, 255],
      no_connect: [127, 156, 255, 255],
      pin: [224, 108, 92, 255],
      pin_name: [92, 214, 208, 255],
      pin_number: [224, 108, 92, 255],
      field: [92, 214, 208, 255],
      label: [232, 230, 224, 255],
      global_label: [255, 138, 112, 255],
      hier_label: [255, 138, 112, 255],
      power: [224, 108, 92, 255],
      sheet_pin: [192, 140, 224, 255],
      text: [232, 230, 224, 255],
      erc_error: [255, 82, 82, 255],
      erc_warning: [255, 179, 46, 255],
      highlight: [255, 200, 87, 200],
    },
  },
};

/** `rgb(r g b / a)` with alpha 0–1. */
export function toCss([r, g, b, a]: Rgba | number[]): string {
  return `rgb(${r} ${g} ${b} / ${+(a / 255).toFixed(3)})`;
}

/** Pixi colour: `0xRRGGBB` and alpha 0–1. */
export function toPixi([r, g, b, a]: Rgba): { color: number; alpha: number } {
  return { color: (r << 16) | (g << 8) | b, alpha: a / 255 };
}

/** CSS custom properties `--color-sch-<role>` and `--color-sch-background`. */
export function cssTokens(name: 'light' | 'dark'): Record<string, string> {
  const t = SCH_THEMES[name];
  const out: Record<string, string> = {
    '--color-sch-background': toCss(t.background),
    '--color-sch-body-background': toCss(t.body_background),
  };
  for (const [role, rgba] of Object.entries(t.roles)) out[`--color-sch-${role}`] = toCss(rgba);
  return out;
}
