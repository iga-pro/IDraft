// Net labels: each click puts one down, and the text counts on
// (`D0`, `D1`, …) as the core's `next_label` does.
import type { Mm, Overlay, Step, ToolEvent } from './types';

export type LabelKind = 'local' | 'global' | 'hierarchical';

export interface LabelState {
  sheet: string | null;
  kind: LabelKind;
  text: string;
  cursor: Mm | null;
}

export const labelStart = (sheet: string | null, kind: LabelKind, text: string): LabelState => ({
  sheet,
  kind,
  text,
  cursor: null,
});

/**
 * The next label after `text`: a trailing number goes up by one, keeping its
 * zero padding while it fits (`D0` → `D1`, `A9` → `A10`, `D09` → `D10`).
 * Text without a trailing number stays the same.
 */
export function nextLabel(text: string): string {
  const m = /^(.*?)(\d+)$/.exec(text);
  if (!m) return text;
  const [, head, num] = m;
  const n = (BigInt(num) + 1n).toString();
  return head + n.padStart(num.length, '0');
}

function overlay(s: LabelState): Overlay[] {
  return s.cursor ? [{ k: 'text', at: s.cursor, text: s.text }] : [];
}

export function labelStep(s: LabelState, e: ToolEvent): Step<LabelState> {
  switch (e.type) {
    case 'move': {
      const next = { ...s, cursor: e.at };
      return { state: next, overlay: overlay(next) };
    }
    case 'down': {
      const params = {
        ...(s.sheet ? { sheet: s.sheet } : {}),
        kind: s.kind,
        text: s.text,
        at: e.at,
      };
      const next = { ...s, cursor: e.at, text: nextLabel(s.text) };
      return {
        state: next,
        overlay: overlay(next),
        commands: [{ id: 'sch_add_net_label', params }],
      };
    }
    case 'action':
      if (e.action === 'cancel') return { state: s, overlay: [], done: true };
      return { state: s, overlay: overlay(s) };
    default:
      return { state: s, overlay: overlay(s) };
  }
}
