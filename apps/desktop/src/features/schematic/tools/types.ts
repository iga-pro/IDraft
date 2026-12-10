// Editing tools are pure state machines: `(state, event) → step`. The canvas
// feeds them pointer and key events in millimetres (snapped to the grid) and
// draws `overlay`; `commands` go to the core, several as one undo step.
import type { Action } from '../keymaps';

/** A point on the sheet, millimetres, y down (as the core's commands take). */
export type Mm = [number, number];

/** KiCad's default schematic grid, 50 mil. */
export const GRID_MM = 1.27;

export const snap = ([x, y]: Mm, grid = GRID_MM): Mm => [
  Math.round(x / grid) * grid,
  Math.round(y / grid) * grid,
];

export const same = (a: Mm, b: Mm) => Math.abs(a[0] - b[0]) < 1e-6 && Math.abs(a[1] - b[1]) < 1e-6;

export type ToolEvent =
  /** `hit`: the object under the cursor; `pin`: the point is a pin's end. */
  | { type: 'down'; at: Mm; hit: string | null; pin: boolean }
  | { type: 'move'; at: Mm }
  | { type: 'up'; at: Mm }
  | { type: 'dblclick'; at: Mm }
  | { type: 'action'; action: Action };

export interface Command {
  id: string;
  params: Record<string, unknown>;
}

export type Overlay =
  | { k: 'line'; a: Mm; b: Mm }
  | { k: 'box'; a: Mm; b: Mm }
  | { k: 'cross'; at: Mm }
  | { k: 'text'; at: Mm; text: string };

export interface Step<S> {
  state: S;
  overlay: Overlay[];
  /** Sent in order, as one undo step. */
  commands?: Command[];
  /** The tool is finished: the canvas goes back to selecting. */
  done?: boolean;
}
