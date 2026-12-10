// What a drag shows before it is let go: each dragged object's box moved by
// the drag, and each attached wire stretched from its fixed end to its
// moved end (the ends `sch_attached_wires` reports, as `sch_move` will).
import type { Chunk, Pn } from '../../../lib/ipc';
import type { Mm, Overlay } from './types';

const NM = 1_000_000;

export interface AttachedEnd {
  wire: string;
  end: string;
}

const mm = (p: Pn): Mm => [p[0] / NM, p[1] / NM];

export function dragPreview(
  chunks: Map<string, Chunk>,
  drag: { ids: string[]; from: Mm; to: Mm },
  ends: AttachedEnd[],
): Overlay[] {
  const dx = drag.to[0] - drag.from[0];
  const dy = drag.to[1] - drag.from[1];
  if (dx === 0 && dy === 0) return [];
  const shift = ([x, y]: Mm): Mm => [x + dx, y + dy];
  const out: Overlay[] = [];
  for (const id of drag.ids) {
    const c = chunks.get(id);
    if (c) out.push({ k: 'box', a: shift(mm(c.bbox.min)), b: shift(mm(c.bbox.max)) });
  }
  for (const { wire, end } of ends) {
    const line = chunks.get(wire)?.prims.find((p) => p.k === 'line');
    if (!line || line.k !== 'line') continue;
    const [moved, fixed] = end === 'a' ? [line.a, line.b] : [line.b, line.a];
    out.push({ k: 'line', a: mm(fixed), b: shift(mm(moved)) });
  }
  return out;
}
