import { describe, expect, it } from 'vitest';
import type { Chunk } from '../../../lib/ipc';
import { dragPreview } from './dragPreview';

const MM = 1_000_000;

describe('dragPreview', () => {
  it('shows the dragged objects moved and their wires stretched', () => {
    const chunks = new Map<string, Chunk>([
      ['R1', { owner: 'R1', bbox: { min: [0, 0], max: [2 * MM, 5 * MM] }, prims: [] }],
      [
        'W1',
        {
          owner: 'W1',
          bbox: { min: [MM, 5 * MM], max: [MM, 10 * MM] },
          prims: [{ k: 'line', a: [MM, 5 * MM], b: [MM, 10 * MM], w: 0, role: 'wire' }],
        },
      ],
    ]);
    const overlay = dragPreview(chunks, { ids: ['R1'], from: [0, 0], to: [2.54, 0] }, [
      { wire: 'W1', end: 'a' },
    ]);
    expect(overlay).toEqual([
      { k: 'box', a: [2.54, 0], b: [4.54, 5] },
      { k: 'line', a: [1, 10], b: [3.54, 5] },
    ]);
  });

  it('shows nothing before the pointer moves', () => {
    expect(dragPreview(new Map(), { ids: ['R1'], from: [1, 1], to: [1, 1] }, [])).toEqual([]);
  });
});
