import jsQR from 'jsqr';
import { describe, expect, it } from 'vitest';
import { DONATIONS } from '../../config/official';
import { DOT, DOT_INSET, DOT_RADIUS, FINDER, qrLayout, type QrLayout } from './qr';

/** Is the point (u, v), in module units within one module, inside the drawn rounded dot? */
function inDot(u: number, v: number) {
  const a = u - DOT_INSET;
  const b = v - DOT_INSET;
  if (a < 0 || b < 0 || a > DOT || b > DOT) return false;
  const cx = Math.min(Math.max(a, DOT_RADIUS), DOT - DOT_RADIUS);
  const cy = Math.min(Math.max(b, DOT_RADIUS), DOT - DOT_RADIUS);
  return (a - cx) ** 2 + (b - cy) ** 2 <= DOT_RADIUS ** 2;
}

/**
 * Draws a layout with a 4-module quiet zone at `scale` pixels per module (fractional
 * allowed, anti-aliased by 4x4 supersampling, as a screen does). `dots` draws data
 * modules as the rounded dots the dialog shows; otherwise as full squares.
 */
function raster(l: QrLayout, scale = 6, dots = false) {
  const quiet = 4;
  const side = Math.ceil((l.size + quiet * 2) * scale);
  const data = new Uint8ClampedArray(side * side * 4).fill(255);
  const data_ = new Set(l.dots.map(([x, y]) => y * l.size + x));
  const eye = (x: number, y: number) =>
    l.finders.some(([fx, fy]) => {
      const a = x - fx;
      const b = y - fy;
      if (a < 0 || b < 0 || a >= FINDER || b >= FINDER) return false;
      return (
        a === 0 ||
        b === 0 ||
        a === FINDER - 1 ||
        b === FINDER - 1 ||
        (a >= 2 && a <= 4 && b >= 2 && b <= 4)
      );
    });
  const darkAt = (mx: number, my: number) => {
    const x = Math.floor(mx);
    const y = Math.floor(my);
    if (x < 0 || y < 0 || x >= l.size || y >= l.size) return false;
    if (eye(x, y)) return true;
    if (!data_.has(y * l.size + x)) return false;
    return !dots || inDot(mx - x, my - y);
  };
  const ss = 4;
  for (let py = 0; py < side; py++)
    for (let px = 0; px < side; px++) {
      let hits = 0;
      for (let sy = 0; sy < ss; sy++)
        for (let sx = 0; sx < ss; sx++)
          if (
            darkAt((px + (sx + 0.5) / ss) / scale - quiet, (py + (sy + 0.5) / ss) / scale - quiet)
          )
            hits++;
      const i = (py * side + px) * 4;
      data[i] = data[i + 1] = data[i + 2] = Math.round(255 * (1 - hits / (ss * ss)));
    }
  return { data, side };
}

describe('qrLayout', () => {
  it.each(DONATIONS.map((d) => [d.id, d.address]))(
    '%s reads back with the coin hole in the middle',
    (_id, address) => {
      const l = qrLayout(address);
      expect(l.hole).not.toBeNull();
      const { data, side } = raster(l);
      expect(jsQR(data, side, side)?.data).toBe(address);
    },
  );

  // The dialog draws 3-6 screen pixels per module depending on the screen and the code's
  // version, never on whole pixels; scanners must read the rounded dots at every one.
  it.each(DONATIONS.map((d) => [d.id, d.address]))(
    '%s reads back as the rounded dots the dialog draws',
    (_id, address) => {
      for (const scale of [3.5, 4, 4.5, 5, 5.6, 6, 7, 8]) {
        const { data, side } = raster(qrLayout(address), scale, true);
        expect(jsQR(data, side, side)?.data, `at ${scale} px per module`).toBe(address);
      }
    },
  );

  it('keeps the hole small enough for error correction', () => {
    for (const { address } of DONATIONS) {
      const l = qrLayout(address);
      const hole = l.hole!.to - l.hole!.from;
      expect(hole % 2).toBe(1);
      expect((hole * hole) / (l.size * l.size)).toBeLessThan(0.07);
    }
  });

  it('draws the three corner eyes apart from the dots', () => {
    const l = qrLayout('IDraft');
    expect(l.finders).toEqual([
      [0, 0],
      [l.size - FINDER, 0],
      [0, l.size - FINDER],
    ]);
    const inEye = ([x, y]: [number, number]) =>
      l.finders.some(([fx, fy]) => x >= fx && x < fx + FINDER && y >= fy && y < fy + FINDER);
    expect(l.dots.some(inEye)).toBe(false);
  });
});
