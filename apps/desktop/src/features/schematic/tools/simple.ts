// One click, one object: junction, no-connect flag, text, power symbol,
// bus entry, sheet box. `rotate` turns the bus entry.
import type { Mm, Overlay, Step, ToolEvent } from './types';

export type SimpleTool = 'junction' | 'no_connect' | 'text' | 'power' | 'bus_entry' | 'sheet';

const ENTRY_TURN = ['down_right', 'down_left', 'up_left', 'up_right'] as const;

export interface SimpleState {
  sheet: string | null;
  tool: SimpleTool;
  /** The text of `text`, the net name of `power`, the name of `sheet`. */
  text: string;
  /** Index into the bus entry directions. */
  turn: number;
  cursor: Mm | null;
}

export const simpleStart = (sheet: string | null, tool: SimpleTool, text = ''): SimpleState => ({
  sheet,
  tool,
  text,
  turn: 0,
  cursor: null,
});

function overlay(s: SimpleState): Overlay[] {
  if (!s.cursor) return [];
  return s.text
    ? [
        { k: 'cross', at: s.cursor },
        { k: 'text', at: s.cursor, text: s.text },
      ]
    : [{ k: 'cross', at: s.cursor }];
}

function command(s: SimpleState, at: Mm) {
  const base = { ...(s.sheet ? { sheet: s.sheet } : {}), at };
  switch (s.tool) {
    case 'junction':
      return { id: 'sch_add_junction', params: base };
    case 'no_connect':
      return { id: 'sch_add_no_connect', params: base };
    case 'text':
      return { id: 'sch_add_text', params: { ...base, text: s.text } };
    case 'power':
      return { id: 'sch_add_power', params: { ...base, name: s.text } };
    case 'bus_entry':
      return { id: 'sch_add_bus_entry', params: { ...base, direction: ENTRY_TURN[s.turn] } };
    case 'sheet':
      return {
        id: 'sch_add_sheet',
        params: { ...(s.sheet ? { parent: s.sheet } : {}), at, name: s.text },
      };
  }
}

export function simpleStep(s: SimpleState, e: ToolEvent): Step<SimpleState> {
  switch (e.type) {
    case 'move': {
      const next = { ...s, cursor: e.at };
      return { state: next, overlay: overlay(next) };
    }
    case 'down': {
      const next = { ...s, cursor: e.at };
      return { state: next, overlay: overlay(next), commands: [command(s, e.at)] };
    }
    case 'action':
      if (e.action === 'cancel') return { state: s, overlay: [], done: true };
      if (e.action === 'rotate' && s.tool === 'bus_entry') {
        const next = { ...s, turn: (s.turn + 1) % ENTRY_TURN.length };
        return { state: next, overlay: overlay(next) };
      }
      return { state: s, overlay: overlay(s) };
    default:
      return { state: s, overlay: overlay(s) };
  }
}
