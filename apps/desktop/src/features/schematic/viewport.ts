// The canvas camera: world coordinates are nanometres (y down), the screen
// is CSS pixels. `scale` is pixels per millimetre.
import type { Bbox, Pn } from '../../lib/ipc';

export const MIN_SCALE = 0.05;
export const MAX_SCALE = 50;
const NM = 1_000_000;

export interface Viewport {
  /** World point at the screen's top-left corner. */
  x: number;
  y: number;
  /** Pixels per millimetre. */
  scale: number;
}

export function worldToScreen(v: Viewport, p: Pn): [number, number] {
  return [((p[0] - v.x) * v.scale) / NM, ((p[1] - v.y) * v.scale) / NM];
}

export function screenToWorld(v: Viewport, s: [number, number]): Pn {
  return [v.x + (s[0] * NM) / v.scale, v.y + (s[1] * NM) / v.scale];
}

const clamp = (s: number) => Math.min(MAX_SCALE, Math.max(MIN_SCALE, s));

/** Zooms by `factor`, keeping the world point under `at` (screen) in place. */
export function zoomAt(v: Viewport, at: [number, number], factor: number): Viewport {
  const scale = clamp(v.scale * factor);
  const w = screenToWorld(v, at);
  return { scale, x: w[0] - (at[0] * NM) / scale, y: w[1] - (at[1] * NM) / scale };
}

/** Moves the view by a screen distance. */
export function pan(v: Viewport, dx: number, dy: number): Viewport {
  return { ...v, x: v.x - (dx * NM) / v.scale, y: v.y - (dy * NM) / v.scale };
}

/** The view that shows `box` whole in a `width` × `height` screen. */
export function fit(box: Bbox, width: number, height: number, margin = 0.04): Viewport {
  const w = Math.max(box.max[0] - box.min[0], NM);
  const h = Math.max(box.max[1] - box.min[1], NM);
  const usable = 1 - 2 * margin;
  const scale = clamp(Math.min((width * usable * NM) / w, (height * usable * NM) / h));
  const cx = (box.min[0] + box.max[0]) / 2;
  const cy = (box.min[1] + box.max[1]) / 2;
  return { scale, x: cx - (width / 2) * (NM / scale), y: cy - (height / 2) * (NM / scale) };
}

/** An A4 sheet (297 × 210 mm): what an empty project shows. */
const A4: Bbox = { min: [0, 0], max: [297 * NM, 210 * NM] };

/**
 * What "fit the sheet" shows: the sheet's frame, else everything drawn,
 * else an A4 sheet (an empty project, before its first part).
 */
export function sheetBox(
  chunks: Iterable<{ owner: string; bbox: Bbox }>,
  sheet: string | null,
): Bbox {
  let frame: Bbox | null = null;
  let all: Bbox | null = null;
  for (const c of chunks) {
    if (c.owner === `frame:${sheet}`) frame = c.bbox;
    all = all
      ? {
          min: [Math.min(all.min[0], c.bbox.min[0]), Math.min(all.min[1], c.bbox.min[1])],
          max: [Math.max(all.max[0], c.bbox.max[0]), Math.max(all.max[1], c.bbox.max[1])],
        }
      : c.bbox;
  }
  return frame ?? all ?? A4;
}
