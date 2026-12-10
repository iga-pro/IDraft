// Wire and bus drawing: clicks add 90° corners (horizontal first, `/` turns
// the posture), a click on a pin or a double click ends the run.
import { same, type Command, type Mm, type Overlay, type Step, type ToolEvent } from './types';

export interface WireState {
  bus: boolean;
  sheet: string | null;
  points: Mm[];
  cursor: Mm | null;
  /** `h`: leave the last point horizontally, then turn; `v`: vertically first. */
  posture: 'h' | 'v';
}

export const wireStart = (sheet: string | null, bus = false): WireState => ({
  bus,
  sheet,
  points: [],
  cursor: null,
  posture: 'h',
});

/** The corner between `from` and `to` in the given posture (none when in line). */
function corner(from: Mm, to: Mm, posture: 'h' | 'v'): Mm | null {
  if (from[0] === to[0] || from[1] === to[1]) return null;
  return posture === 'h' ? [to[0], from[1]] : [from[0], to[1]];
}

function extend(points: Mm[], to: Mm, posture: 'h' | 'v'): Mm[] {
  const last = points[points.length - 1];
  const out = [...points];
  const c = corner(last, to, posture);
  if (c) out.push(c);
  if (!same(out[out.length - 1], to)) out.push(to);
  return out;
}

function overlay(s: WireState): Overlay[] {
  if (!s.points.length) return s.cursor ? [{ k: 'cross', at: s.cursor }] : [];
  const pts = s.cursor ? extend(s.points, s.cursor, s.posture) : s.points;
  const out: Overlay[] = [];
  for (let i = 1; i < pts.length; i++) out.push({ k: 'line', a: pts[i - 1], b: pts[i] });
  return out;
}

function finish(s: WireState): Step<WireState> {
  const points = s.points.filter((p, i) => i === 0 || !same(p, s.points[i - 1]));
  const next = { ...s, points: [] };
  if (points.length < 2) return { state: next, overlay: overlay(next) };
  const command: Command = {
    id: s.bus ? 'sch_add_bus' : 'sch_add_wire',
    params: { ...(s.sheet ? { sheet: s.sheet } : {}), points },
  };
  return { state: next, overlay: overlay(next), commands: [command] };
}

export function wireStep(s: WireState, e: ToolEvent): Step<WireState> {
  switch (e.type) {
    case 'move': {
      const next = { ...s, cursor: e.at };
      return { state: next, overlay: overlay(next) };
    }
    case 'down': {
      if (!s.points.length) {
        const next = { ...s, points: [e.at], cursor: e.at };
        return { state: next, overlay: overlay(next) };
      }
      const next = { ...s, points: extend(s.points, e.at, s.posture), cursor: e.at };
      return e.pin ? finish(next) : { state: next, overlay: overlay(next) };
    }
    case 'dblclick':
      return finish(s.points.length ? { ...s, points: extend(s.points, e.at, s.posture) } : s);
    case 'action':
      if (e.action === 'posture') {
        const next: WireState = { ...s, posture: s.posture === 'h' ? 'v' : 'h' };
        return { state: next, overlay: overlay(next) };
      }
      if (e.action === 'cancel') {
        if (!s.points.length) return { state: s, overlay: [], done: true };
        const next = { ...s, points: [] };
        return { state: next, overlay: overlay(next) };
      }
      return { state: s, overlay: overlay(s) };
    default:
      return { state: s, overlay: overlay(s) };
  }
}
