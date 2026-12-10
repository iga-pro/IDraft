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
