import { describe, expect, it } from 'vitest';
import type { Chunk, Prim } from '../../lib/ipc';
import { hitTest, pinEndAt } from './hitTest';

const MM = 1_000_000;
const p = (x: number, y: number): [number, number] => [x * MM, y * MM];

function chunk(owner: string, prims: Prim[]): Chunk {
  const xs = prims.flatMap((q) => ('a' in q ? [q.a[0], q.b[0]] : []));
  const ys = prims.flatMap((q) => ('a' in q ? [q.a[1], q.b[1]] : []));
  return {
    owner,
    bbox: { min: [Math.min(...xs), Math.min(...ys)], max: [Math.max(...xs), Math.max(...ys)] },
    prims,
  };
}

describe('hitTest', () => {
  // Part A's body covers 0..10 mm; part B's pin lies over it.
  const a = chunk('A', [
    { k: 'rect', a: p(0, 0), b: p(10, 10), w: 0.254 * MM, fill: 'background', role: 'body_fill' },
    { k: 'rect', a: p(0, 0), b: p(10, 10), w: 0.254 * MM, fill: 'none', role: 'body' },
  ]);
  const b = chunk('B', [{ k: 'line', a: p(5, 2), b: p(5, 8), w: 0.152 * MM, role: 'pin' }]);
  const frame = chunk('frame:S', [
    { k: 'rect', a: p(-50, -50), b: p(50, 50), w: 0.2 * MM, fill: 'none', role: 'frame' },
  ]);
  const chunks = [frame, b, a];
  const scale = 10; // px per mm

  it('hit_test_picks_pin_over_body', () => {
    expect(hitTest(chunks, p(5, 5), 4, scale)).toBe('B');
    // Inside the filled body, away from the pin.
    expect(hitTest(chunks, p(2, 5), 4, scale)).toBe('A');
    // The frame is never picked; empty space gives nothing.
    expect(hitTest(chunks, p(-50, 0), 4, scale)).toBeNull();
    expect(hitTest(chunks, p(30, 30), 4, scale)).toBeNull();
  });

  it('tolerance is in screen pixels', () => {
    // 0.3 mm from the pin line is 3 px at 10 px/mm and 30 px at 100 px/mm.
    const only = [b];
    expect(hitTest(only, p(5.3, 5), 4, 10)).toBe('B');
    expect(hitTest(only, p(5.3, 5), 4, 100)).toBeNull();
  });

  it('pin_end_at_finds_either_end_of_a_pin', () => {
    expect(pinEndAt(chunks, p(5, 2))).toBe(true);
    expect(pinEndAt(chunks, p(5, 8))).toBe(true);
    expect(pinEndAt(chunks, p(5, 5))).toBe(false);
    expect(pinEndAt(chunks, p(0, 0))).toBe(false);
  });
});
