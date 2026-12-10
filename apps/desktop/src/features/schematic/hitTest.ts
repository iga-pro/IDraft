// What is under the cursor: the owner of the topmost primitive within a few
// screen pixels. Frames are never picked.
import { ROLES, type Chunk, type Pn, type Prim, type Role } from '../../lib/ipc';

const NM = 1_000_000;
const RANK = new Map<Role, number>(ROLES.map((r, i) => [r, i]));

function segDist(p: Pn, a: Pn, b: Pn): number {
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const len2 = dx * dx + dy * dy;
  const t =
    len2 === 0 ? 0 : Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2));
  return Math.hypot(p[0] - (a[0] + t * dx), p[1] - (a[1] + t * dy));
}

function polyDist(p: Pn, pts: Pn[], closed: boolean): number {
  let d = Infinity;
  const n = closed ? pts.length : pts.length - 1;
  for (let i = 0; i < n; i++) d = Math.min(d, segDist(p, pts[i], pts[(i + 1) % pts.length]));
  return d;
}

function inside(p: Pn, pts: Pn[]): boolean {
  let hit = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [xi, yi] = pts[i];
    const [xj, yj] = pts[j];
    if (yi > p[1] !== yj > p[1] && p[0] < ((xj - xi) * (p[1] - yi)) / (yj - yi) + xi) hit = !hit;
  }
  return hit;
}

/** Points along an arc through three points (a polyline is close enough). */
export function arcPoints(start: Pn, mid: Pn, end: Pn, steps = 16): Pn[] {
  const [ax, ay] = start;
  const [bx, by] = mid;
  const [cx, cy] = end;
  const d = 2 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
  if (Math.abs(d) < 1e-9) return [start, end];
  const ux =
    ((ax * ax + ay * ay) * (by - cy) +
      (bx * bx + by * by) * (cy - ay) +
      (cx * cx + cy * cy) * (ay - by)) /
    d;
  const uy =
    ((ax * ax + ay * ay) * (cx - bx) +
      (bx * bx + by * by) * (ax - cx) +
      (cx * cx + cy * cy) * (bx - ax)) /
    d;
  const r = Math.hypot(ax - ux, ay - uy);
  const a0 = Math.atan2(ay - uy, ax - ux);
  const am = Math.atan2(by - uy, bx - ux);
  let a1 = Math.atan2(cy - uy, cx - ux);
  // Go the way that passes through `mid`.
  const norm = (a: number) => ((a % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
  const ccw = norm(am - a0) < norm(a1 - a0);
  const sweep = ccw ? norm(a1 - a0) : -norm(a0 - a1);
  a1 = a0 + sweep;
  const out: Pn[] = [];
  for (let i = 0; i <= steps; i++) {
    const a = a0 + ((a1 - a0) * i) / steps;
    out.push([ux + r * Math.cos(a), uy + r * Math.sin(a)]);
  }
  return out;
}

/** Distance from `p` to the primitive's ink; 0 inside filled shapes. */
export function primDistance(p: Pn, q: Prim): number {
  switch (q.k) {
    case 'line':
      return segDist(p, q.a, q.b) - q.w / 2;
    case 'arc':
      return polyDist(p, arcPoints(q.start, q.mid, q.end), false) - q.w / 2;
    case 'circle': {
      const d = Math.hypot(p[0] - q.c[0], p[1] - q.c[1]);
      if (q.fill !== 'none' && d <= q.r) return 0;
      return Math.abs(d - q.r) - q.w / 2;
    }
    case 'rect': {
      const pts: Pn[] = [q.a, [q.b[0], q.a[1]], q.b, [q.a[0], q.b[1]]];
      if (q.fill !== 'none' && inside(p, pts)) return 0;
      return polyDist(p, pts, true) - q.w / 2;
    }
    case 'poly':
      if (q.fill !== 'none' && inside(p, q.pts)) return 0;
      return polyDist(p, q.pts, q.fill !== 'none') - q.w / 2;
    case 'path': {
      // Letters: their box is close enough to pick text by.
      const xs = q.d.flatMap((c) => c.slice(1).filter((_, i) => i % 2 === 0) as number[]);
      const ys = q.d.flatMap((c) => c.slice(1).filter((_, i) => i % 2 === 1) as number[]);
      if (xs.length === 0) return Infinity;
      const dx = Math.max(Math.min(...xs) - p[0], 0, p[0] - Math.max(...xs));
      const dy = Math.max(Math.min(...ys) - p[1], 0, p[1] - Math.max(...ys));
      return Math.hypot(dx, dy);
    }
  }
}

/**
 * The owner under world point `p`: among chunks with a primitive within
 * `tolerancePx` screen pixels (at `scale` px/mm), the one whose hit primitive
 * has the highest role; ties go to the smaller chunk.
 */
export function hitTest(
  chunks: Iterable<Chunk>,
  p: Pn,
  tolerancePx: number,
  scale: number,
): string | null {
  const tol = (tolerancePx * NM) / scale;
  let best: { owner: string; rank: number; area: number } | null = null;
  for (const c of chunks) {
    if (c.owner.startsWith('frame:')) continue;
    const { min, max } = c.bbox;
    if (p[0] < min[0] - tol || p[0] > max[0] + tol || p[1] < min[1] - tol || p[1] > max[1] + tol)
      continue;
    let rank = -1;
    for (const q of c.prims) {
      const r = RANK.get(q.role) ?? 0;
      if (r > rank && primDistance(p, q) <= tol) rank = r;
    }
    if (rank < 0) continue;
    const area = (max[0] - min[0]) * (max[1] - min[1]);
    if (!best || rank > best.rank || (rank === best.rank && area < best.area)) {
      best = { owner: c.owner, rank, area };
    }
  }
  return best?.owner ?? null;
}

/** Whether a pin ends at `p` (nm): where a wire being drawn stops. */
export function pinEndAt(chunks: Iterable<Chunk>, p: Pn): boolean {
  const near = (q: Pn) => Math.abs(q[0] - p[0]) < 1000 && Math.abs(q[1] - p[1]) < 1000;
  for (const c of chunks) {
    const { min, max } = c.bbox;
    if (p[0] < min[0] || p[0] > max[0] || p[1] < min[1] || p[1] > max[1]) continue;
    for (const q of c.prims) {
      if (q.role === 'pin' && q.k === 'line' && (near(q.a) || near(q.b))) return true;
    }
  }
  return false;
}
