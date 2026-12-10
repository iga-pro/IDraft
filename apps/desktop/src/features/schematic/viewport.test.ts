import { describe, expect, it } from 'vitest';
import {
  fit,
  MAX_SCALE,
  MIN_SCALE,
  screenToWorld,
  worldToScreen,
  zoomAt,
  type Viewport,
  sheetBox,
} from './viewport';

const MM = 1_000_000;

describe('viewport', () => {
  it('viewport_round_trip_and_zoom_limits', () => {
    const v: Viewport = { x: 10 * MM, y: -5 * MM, scale: 4 };
    // 4 px per mm: a point 2.5 mm right of the left edge is 10 px in.
    expect(worldToScreen(v, [12.5 * MM, -5 * MM])).toEqual([10, 0]);
    const w = screenToWorld(v, [123, 45]);
    const s = worldToScreen(v, w);
    expect(s[0]).toBeCloseTo(123, 9);
    expect(s[1]).toBeCloseTo(45, 9);

    // The point under the cursor stays put while zooming.
    const z = zoomAt(v, [200, 100], 2);
    expect(z.scale).toBe(8);
    const before = screenToWorld(v, [200, 100]);
    const after = screenToWorld(z, [200, 100]);
    expect(after[0]).toBeCloseTo(before[0], 3);
    expect(after[1]).toBeCloseTo(before[1], 3);

    expect(zoomAt(v, [0, 0], 1e9).scale).toBe(MAX_SCALE);
    expect(zoomAt(v, [0, 0], 1e-9).scale).toBe(MIN_SCALE);
    expect([MIN_SCALE, MAX_SCALE]).toEqual([0.05, 50]);
  });

  it('fit centres the box with a margin', () => {
    const v = fit({ min: [0, 0], max: [297 * MM, 210 * MM] }, 1000, 800);
    const [x0, y0] = worldToScreen(v, [0, 0]);
    const [x1, y1] = worldToScreen(v, [297 * MM, 210 * MM]);
    expect(x1 - x0).toBeLessThanOrEqual(1000);
    expect(y1 - y0).toBeLessThanOrEqual(800);
    expect((x0 + x1) / 2).toBeCloseTo(500, 6);
    expect((y0 + y1) / 2).toBeCloseTo(400, 6);
    // Width-limited: the margin leaves a little space on both sides.
    expect(x0).toBeGreaterThan(0);
    // An empty box does not produce NaN.
    const e = fit({ min: [0, 0], max: [0, 0] }, 1000, 800);
    expect(Number.isFinite(e.scale) && Number.isFinite(e.x)).toBe(true);
  });
});

describe('sheetBox', () => {
  const NM = 1_000_000;
  const c = (owner: string, x0: number, x1: number) => ({
    owner,
    bbox: { min: [x0, 0] as [number, number], max: [x1, 10] as [number, number] },
  });
  it('is the frame of the sheet when it has one', () => {
    expect(sheetBox([c('a', 0, 5), c('frame:S', 0, 100)], 'S')).toEqual(c('', 0, 100).bbox);
  });
  it('is everything drawn when there is no frame', () => {
    expect(sheetBox([c('a', 0, 5), c('b', 20, 30)], 'S')).toEqual(c('', 0, 30).bbox);
  });
  it('an empty project shows an A4 sheet, ready for the first part', () => {
    expect(sheetBox([], null)).toEqual({ min: [0, 0], max: [297 * NM, 210 * NM] });
  });
});
