// Selecting tool: a press on an object and a move drags the selection (or
// that object alone when it is not selected); release sends one `sch_move`.
// `move` (KiCad M) and `drag` (G) pick the selection up without a button:
// it follows the cursor and the next click puts it down. The canvas draws a
// drag itself (`dragPreview`): it knows the objects' boxes.
import { same, type Mm, type Step, type ToolEvent } from './types';

export interface Drag {
  ids: string[];
  from: Mm;
  to: Mm;
  /** Wires stay where they are (`move`); otherwise their ends follow. */
  detach: boolean;
  /** Picked up with a key: follows the cursor until the next click. */
  held: boolean;
}

export interface SelectState {
  sheet: string | null;
  selection: string[];
  cursor: Mm | null;
  drag: Drag | null;
}

export const selectStart = (selection: string[], sheet: string | null): SelectState => ({
  sheet,
  selection,
  cursor: null,
  drag: null,
});

const delta = (d: Drag): Mm => [d.to[0] - d.from[0], d.to[1] - d.from[1]];

function drop(s: SelectState): Step<SelectState> {
  const d = s.drag!;
  const next = { ...s, drag: null };
  if (same(d.from, d.to)) return { state: next, overlay: [] };
  return {
    state: next,
    overlay: [],
    commands: [{ id: 'sch_move', params: { ids: d.ids, delta: delta(d), detach: d.detach } }],
  };
}

export function selectStep(s: SelectState, e: ToolEvent): Step<SelectState> {
  switch (e.type) {
    case 'down': {
      if (s.drag?.held) return drop({ ...s, drag: { ...s.drag, to: e.at } });
      if (!e.hit) return { state: { ...s, drag: null }, overlay: [] };
      const ids = s.selection.includes(e.hit) ? s.selection : [e.hit];
      const drag: Drag = { ids, from: e.at, to: e.at, detach: false, held: false };
      return { state: { ...s, cursor: e.at, drag }, overlay: [] };
    }
    case 'move': {
      const next = { ...s, cursor: e.at, drag: s.drag && { ...s.drag, to: e.at } };
      return { state: next, overlay: [] };
    }
    case 'up':
      if (!s.drag || s.drag.held) return { state: s, overlay: [] };
      return drop({ ...s, drag: { ...s.drag, to: e.at } });
    case 'action':
      if (e.action === 'cancel') return { state: { ...s, drag: null }, overlay: [] };
      if ((e.action === 'move' || e.action === 'drag') && s.selection.length && s.cursor) {
        const drag: Drag = {
          ids: s.selection,
          from: s.cursor,
          to: s.cursor,
          detach: e.action === 'move',
          held: true,
        };
        return { state: { ...s, drag }, overlay: [] };
      }
      return { state: s, overlay: [] };
    default:
      return { state: s, overlay: [] };
  }
}
