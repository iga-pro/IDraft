import { describe, expect, it } from 'vitest';
import type { PathCmd } from '../../lib/ipc';
import { glyphGroups } from './pixiScene';

const square = (x: number, y: number, s: number): PathCmd[] => [
  ['M', x, y],
  ['L', x + s, y],
  ['L', x + s, y + s],
  ['L', x, y + s],
  ['Z'],
];

describe('glyphGroups', () => {
  it('keeps a hole with the outline around it and splits the letters', () => {
    // "o" = outer 0..10 with a hole 3..7; then a lone "l" at 20..30.
    const d = [...square(0, 0, 10), ...square(3, 3, 4), ...square(20, 0, 10)];
    const groups = glyphGroups(d);
    expect(groups).toHaveLength(2);
    expect(groups[0]).toEqual([...square(0, 0, 10), ...square(3, 3, 4)]);
    expect(groups[1]).toEqual(square(20, 0, 10));
  });

  it('a hole inside a hole’s island stays with the outermost outline', () => {
    const d = [...square(0, 0, 30), ...square(5, 5, 20), ...square(10, 10, 10)];
    expect(glyphGroups(d)).toHaveLength(1);
  });
});
