// Which tool an action starts, and the commands key actions send for the
// selection. The canvas keeps one active tool and feeds it events.
import type { Action } from '../keymaps';
import { labelStart, labelStep, type LabelKind, type LabelState } from './label';
import { placeStart, placeStep, type PlaceSpec, type PlaceState } from './place';
import { selectStart, selectStep, type SelectState } from './select';
import { simpleStart, simpleStep, type SimpleState, type SimpleTool } from './simple';
import type { Command, Step, ToolEvent } from './types';
import { wireStart, wireStep, type WireState } from './wire';

/** The tool in hand: `select`, `place` (a library part), or an editing action. */
export type Tool = 'select' | 'place' | Action;

export interface ToolArgs {
  place?: PlaceSpec;
  /** Label text, power net, text or sheet name, asked when the tool starts. */
  text?: string;
}

export type Active =
  | { kind: 'select'; state: SelectState }
  | { kind: 'wire'; state: WireState }
  | { kind: 'place'; state: PlaceState }
  | { kind: 'label'; state: LabelState }
  | { kind: 'simple'; state: SimpleState };

const LABELS: Partial<Record<Tool, LabelKind>> = {
  label: 'local',
  global_label: 'global',
  hier_label: 'hierarchical',
};

const SIMPLE: Partial<Record<Tool, SimpleTool>> = {
  junction: 'junction',
  no_connect: 'no_connect',
  text: 'text',
  power: 'power',
  bus_entry: 'bus_entry',
  sheet: 'sheet',
};

/** Tools that need a text (asked in a small dialog) before the first click. */
export function textNeeded(tool: Tool): boolean {
  return tool in LABELS || tool === 'text' || tool === 'power' || tool === 'sheet';
}

/** Actions that pick a tool (the rest act on the selection or the active tool). */
export function isToolAction(a: Action): boolean {
  return a === 'wire' || a === 'bus' || a in LABELS || a in SIMPLE;
}

/** The tool in hand for a store state: what the canvas starts with. */
export function activeFor(s: {
  tool: Tool;
  toolArgs: ToolArgs;
  sheet: string | null;
  selection: Set<string>;
}): Active {
  return startTool(s.tool, s.toolArgs, s.sheet, [...s.selection]);
}

export function startTool(
  tool: Tool,
  args: ToolArgs,
  sheet: string | null,
  selection: string[],
): Active {
  if (tool === 'wire' || tool === 'bus')
    return { kind: 'wire', state: wireStart(sheet, tool === 'bus') };
  const label = LABELS[tool];
  if (label) return { kind: 'label', state: labelStart(sheet, label, args.text ?? '') };
  const simple = SIMPLE[tool];
  if (simple) return { kind: 'simple', state: simpleStart(sheet, simple, args.text ?? '') };
  if (tool === 'place' && args.place)
    return { kind: 'place', state: placeStart(sheet, args.place) };
  return { kind: 'select', state: selectStart(selection, sheet) };
}

export function stepActive(a: Active, e: ToolEvent): { active: Active; step: Step<unknown> } {
  switch (a.kind) {
    case 'select': {
      const step = selectStep(a.state, e);
      return { active: { kind: a.kind, state: step.state }, step };
    }
    case 'wire': {
      const step = wireStep(a.state, e);
      return { active: { kind: a.kind, state: step.state }, step };
    }
    case 'place': {
      const step = placeStep(a.state, e);
      return { active: { kind: a.kind, state: step.state }, step };
    }
    case 'label': {
      const step = labelStep(a.state, e);
      return { active: { kind: a.kind, state: step.state }, step };
    }
    case 'simple': {
      const step = simpleStep(a.state, e);
      return { active: { kind: a.kind, state: step.state }, step };
    }
  }
}

/** The command a key action sends for the selected objects, if any. */
export function selectionCommand(action: Action, ids: string[]): Command | null {
  if (!ids.length) return null;
  switch (action) {
    case 'rotate':
      return { id: 'sch_rotate', params: { ids, angle: 90 } };
    case 'mirror_x':
      return { id: 'sch_mirror', params: { ids, axis: 'x' } };
    case 'mirror_y':
      return { id: 'sch_mirror', params: { ids, axis: 'y' } };
    case 'delete':
      return { id: 'sch_delete', params: { ids } };
    default:
      return null;
  }
}
