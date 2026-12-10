// Draws the core's scene with Pixi: a container per role (later roles on
// top), and in it one Graphics per chunk and role. The scene is in
// nanometres; Pixi gets micrometres (curves of letters in nanometres are cut
// into far too many segments). The root container carries the viewport.
import { Container, Graphics, GraphicsPath } from 'pixi.js';
import {
  ROLES,
  type Chunk,
  type PathCmd,
  type Pn,
  type Prim,
  type Role,
  type Violation,
} from '../../lib/ipc';
import { arcPoints } from './hitTest';
import { toPixi, type Rgba, type SchTheme } from './theme';
import type { Overlay } from './tools/types';
import type { Viewport } from './viewport';

const NM = 1_000_000;
/** Nanometres per Pixi unit. */
const U = 1_000;
/** Lines drawn with width 0 (KiCad's "default"): 6 mil. */
const DEFAULT_WIDTH = 152_400;

export interface SceneGraph {
  /** Viewport transform; holds the layers and the overlay. */
  root: Container;
  layers: Map<Role, Container>;
  /** Selection, hover, highlight and ERC markers, redrawn as they change. */
  overlay: Graphics;
  /** Per owner: the chunk drawn and its Graphics. */
  drawn: Map<string, { chunk: Chunk; graphics: Graphics[] }>;
}

export function createSceneGraph(): SceneGraph {
  const root = new Container();
  const layers = new Map<Role, Container>();
  for (const role of ROLES) {
    const c = new Container({ label: role });
    layers.set(role, c);
    root.addChild(c);
  }
  const overlay = new Graphics({ label: 'overlay' });
  root.addChild(overlay);
  return { root, layers, overlay, drawn: new Map() };
}

export function applyViewport(g: SceneGraph, v: Viewport): void {
  const s = (v.scale * U) / NM;
  g.root.scale.set(s);
  g.root.position.set((-v.x / U) * s, (-v.y / U) * s);
}

function traceCmds(path: GraphicsPath, d: PathCmd[]): void {
  for (const [cmd, ...v] of d) {
    const n = v.map((x) => x / U);
    if (cmd === 'M') path.moveTo(n[0], n[1]);
    else if (cmd === 'L') path.lineTo(n[0], n[1]);
    else if (cmd === 'Q') path.quadraticCurveTo(n[0], n[1], n[2], n[3]);
    else if (cmd === 'C') path.bezierCurveTo(n[0], n[1], n[2], n[3], n[4], n[5]);
    else if (cmd === 'Z') path.closePath();
  }
}

function tracePolyline(path: GraphicsPath, pts: Pn[]): void {
  if (pts.length === 0) return;
  path.moveTo(pts[0][0] / U, pts[0][1] / U);
  for (const q of pts.slice(1)) path.lineTo(q[0] / U, q[1] / U);
}

function tracePath(path: GraphicsPath, p: Prim): void {
  switch (p.k) {
    case 'line':
      tracePolyline(path, [p.a, p.b]);
      return;
    case 'arc':
      tracePolyline(path, arcPoints(p.start, p.mid, p.end));
      return;
    case 'circle':
      path.circle(p.c[0] / U, p.c[1] / U, p.r / U);
      return;
    case 'rect': {
      const x = Math.min(p.a[0], p.b[0]);
      const y = Math.min(p.a[1], p.b[1]);
      path.rect(x / U, y / U, Math.abs(p.b[0] - p.a[0]) / U, Math.abs(p.b[1] - p.a[1]) / U);
      return;
    }
    case 'poly':
      tracePolyline(path, p.pts);
      return;
    case 'path':
      traceCmds(path, p.d);
      return;
  }
}

/**
 * Splits a filled outline path into glyphs: each outer contour with the
 * contours inside its box (holes). Pixi's hole search compares every
 * contour of a path with every other, so a whole line of text in one path
 * is very slow.
 */
export function glyphGroups(d: PathCmd[]): PathCmd[][] {
  const subs: { cmds: PathCmd[]; box: [number, number, number, number] }[] = [];
  for (const c of d) {
    if (c[0] === 'M' || subs.length === 0) {
      subs.push({ cmds: [], box: [Infinity, Infinity, -Infinity, -Infinity] });
    }
    const sub = subs[subs.length - 1];
    sub.cmds.push(c);
    for (let i = 1; i + 1 < c.length; i += 2) {
      const x = c[i] as number;
      const y = c[i + 1] as number;
      sub.box = [
        Math.min(sub.box[0], x),
        Math.min(sub.box[1], y),
        Math.max(sub.box[2], x),
        Math.max(sub.box[3], y),
      ];
    }
  }
  const area = (b: number[]) => (b[2] - b[0]) * (b[3] - b[1]);
  const inside = (a: number[], b: number[]) =>
    a[0] >= b[0] && a[1] >= b[1] && a[2] <= b[2] && a[3] <= b[3];
  // Largest first, so a contour's outline is placed before its holes.
  const order = subs.map((_, i) => i).sort((a, b) => area(subs[b].box) - area(subs[a].box));
  const groupOf = new Array<number>(subs.length);
  const outers: number[] = [];
  for (const i of order) {
    const host = outers.find((o) => inside(subs[i].box, subs[o].box));
    if (host === undefined) {
      groupOf[i] = outers.length;
      outers.push(i);
    } else {
      groupOf[i] = groupOf[host];
    }
  }
  const groups: PathCmd[][] = outers.map(() => []);
  // Keep the file order of contours within and between groups.
  const firstOf = new Array<number>(outers.length).fill(Infinity);
  subs.forEach((s, i) => {
    groups[groupOf[i]].push(...s.cmds);
    firstOf[groupOf[i]] = Math.min(firstOf[groupOf[i]], i);
  });
  return groups
    .map((g, k) => ({ g, k }))
    .sort((a, b) => firstOf[a.k] - firstOf[b.k])
    .map((x) => x.g);
}

/** Draws one primitive into `g` in its role's colours. */
export function drawPrim(g: Graphics, p: Prim, theme: SchTheme): void {
  const color = toPixi(theme.roles[p.role]);
  const fill = 'fill' in p ? p.fill : 'none';
  if (fill !== 'none') {
    const style = fill === 'solid' ? color : toPixi(theme.body_background);
    // Letters are filled outlines with holes (o, e, 8 …), found per glyph.
    const parts = p.k === 'path' ? glyphGroups(p.d) : null;
    for (const part of parts ?? [null]) {
      const path = new GraphicsPath();
      if (part) {
        path.checkForHoles = true;
        traceCmds(path, part);
      } else {
        tracePath(path, p);
      }
      g.path(path).fill(style);
    }
  }
  // A filled shape of width 0 (a letter) has no outline; a line always has one.
  if (fill === 'none' || p.w > 0) {
    const path = new GraphicsPath();
    tracePath(path, p);
    g.path(path).stroke({
      ...color,
      width: (p.w > 0 ? p.w : DEFAULT_WIDTH) / U,
      cap: 'round',
      join: 'round',
    });
  }
}

/** Brings the drawing in line with `chunks`: only changed chunks are redrawn. */
export function syncChunks(
  g: SceneGraph,
  chunks: Map<string, Chunk>,
  theme: SchTheme,
  force = false,
): void {
  for (const [owner, d] of g.drawn) {
    if (force || chunks.get(owner) !== d.chunk) {
      for (const x of d.graphics) x.destroy();
      g.drawn.delete(owner);
    }
  }
  for (const [owner, chunk] of chunks) {
    if (g.drawn.has(owner)) continue;
    const byRole = new Map<Role, Graphics>();
    for (const p of chunk.prims) {
      let gr = byRole.get(p.role);
      if (!gr) {
        gr = new Graphics({ label: owner });
        // Off-screen objects are skipped when a frame is drawn (see Canvas).
        gr.cullable = true;
        byRole.set(p.role, gr);
        g.layers.get(p.role)!.addChild(gr);
      }
      drawPrim(gr, p, theme);
    }
    g.drawn.set(owner, { chunk, graphics: [...byRole.values()] });
  }
}

export interface OverlayState {
  chunks: Map<string, Chunk>;
  selection: Set<string>;
  hover: string | null;
  highlight: Set<string>;
  violations: Violation[];
  sheet: string | null;
  /** Pixels per millimetre: outlines stay the same on screen at any zoom. */
  scale: number;
  /** What the tool in hand shows (millimetres); its text is drawn by the page. */
  tool?: Overlay[];
}

function outline(o: Graphics, chunk: Chunk, rgba: Rgba, px: number, nmPerPx: number) {
  const pad = 3 * nmPerPx;
  const { min, max } = chunk.bbox;
  o.rect(
    (min[0] - pad) / U,
    (min[1] - pad) / U,
    (max[0] - min[0] + 2 * pad) / U,
    (max[1] - min[1] + 2 * pad) / U,
  );
  o.stroke({ ...toPixi(rgba), width: (px * nmPerPx) / U });
}

/** Redraws selection, hover, highlight and ERC markers. */
export function drawOverlay(g: SceneGraph, s: OverlayState, theme: SchTheme): void {
  const o = g.overlay;
  o.clear();
  const nmPerPx = NM / s.scale;
  const hl = theme.roles.highlight;
  for (const id of s.highlight) {
    const c = s.chunks.get(id);
    if (c) outline(o, c, hl, 4, nmPerPx);
  }
  for (const id of s.selection) {
    const c = s.chunks.get(id);
    if (c) outline(o, c, hl, 2, nmPerPx);
  }
  if (s.hover !== null && !s.selection.has(s.hover)) {
    const c = s.chunks.get(s.hover);
    if (c) outline(o, c, [hl[0], hl[1], hl[2], 110], 1, nmPerPx);
  }
  for (const v of s.violations) {
    if (v.excluded || v.level === 'off' || v.sheet !== s.sheet) continue;
    const [x, y] = [(v.at[0] * NM) / U, (v.at[1] * NM) / U];
    const r = Math.max(0.9 * NM, 7 * nmPerPx) / U;
    const rgba = v.level === 'error' ? theme.roles.erc_error : theme.roles.erc_warning;
    o.poly([x, y - r, x + r * 0.87, y + r / 2, x - r * 0.87, y + r / 2]);
    o.fill({ ...toPixi(rgba), alpha: 0.85 });
  }
  const at = ([x, y]: [number, number]): [number, number] => [(x * NM) / U, (y * NM) / U];
  const stroke = { ...toPixi(theme.roles.wire), width: (2 * nmPerPx) / U };
  for (const t of s.tool ?? []) {
    if (t.k === 'line') {
      o.moveTo(...at(t.a)).lineTo(...at(t.b));
      o.stroke(stroke);
    } else if (t.k === 'box') {
      const [ax, ay] = at(t.a);
      const [bx, by] = at(t.b);
      o.rect(Math.min(ax, bx), Math.min(ay, by), Math.abs(bx - ax), Math.abs(by - ay));
      o.stroke(stroke);
    } else if (t.k === 'cross') {
      const [x, y] = at(t.at);
      const r = (6 * nmPerPx) / U;
      o.moveTo(x - r, y)
        .lineTo(x + r, y)
        .moveTo(x, y - r)
        .lineTo(x, y + r);
      o.stroke(stroke);
    }
  }
}
