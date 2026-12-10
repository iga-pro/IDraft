// Placing a library part: each click puts one down. A multi-unit part goes
// unit by unit (A, B, …), then the next click starts a new part. `rotate`
// and the mirror keys turn the part before it is placed.
import type { Overlay, Step, ToolEvent, Mm } from './types';

export interface PlaceSpec {
  libId: string;
  /** Units of the part (1 for most). */
  units: number;
  /** Fields to fill, e.g. a library bundle's `Value` and `Footprint`. */
  properties: Record<string, string>;
}

export interface PlaceState {
  sheet: string | null;
  spec: PlaceSpec;
  unit: number;
  rotation: 0 | 90 | 180 | 270;
  mirror: 'none' | 'x' | 'y';
  cursor: Mm | null;
}

export const placeStart = (sheet: string | null, spec: PlaceSpec): PlaceState => ({
  sheet,
  spec,
  unit: 1,
  rotation: 0,
  mirror: 'none',
  cursor: null,
});

function overlay(s: PlaceState): Overlay[] {
  if (!s.cursor) return [];
  const unit = s.spec.units > 1 ? ` ${String.fromCharCode(64 + s.unit)}` : '';
  return [
    { k: 'cross', at: s.cursor },
    { k: 'text', at: s.cursor, text: `${s.spec.libId}${unit}` },
  ];
}

export function placeStep(s: PlaceState, e: ToolEvent): Step<PlaceState> {
  switch (e.type) {
    case 'move': {
      const next = { ...s, cursor: e.at };
      return { state: next, overlay: overlay(next) };
    }
    case 'down': {
      const params: Record<string, unknown> = {
        ...(s.sheet ? { sheet: s.sheet } : {}),
        lib_id: s.spec.libId,
        at: e.at,
        rotation: s.rotation,
        ...(s.mirror !== 'none' ? { mirror: s.mirror } : {}),
        ...(s.spec.units > 1 ? { unit: s.unit } : {}),
        properties: s.spec.properties,
      };
      const next = { ...s, cursor: e.at, unit: s.unit >= s.spec.units ? 1 : s.unit + 1 };
      return { state: next, overlay: overlay(next), commands: [{ id: 'sch_add_symbol', params }] };
    }
    case 'action': {
      let next = s;
      if (e.action === 'rotate')
        next = { ...s, rotation: ((s.rotation + 90) % 360) as PlaceState['rotation'] };
      else if (e.action === 'mirror_x') next = { ...s, mirror: s.mirror === 'x' ? 'none' : 'x' };
      else if (e.action === 'mirror_y') next = { ...s, mirror: s.mirror === 'y' ? 'none' : 'y' };
      else if (e.action === 'cancel') return { state: s, overlay: [], done: true };
      return { state: next, overlay: overlay(next) };
    }
    default:
      return { state: s, overlay: overlay(s) };
  }
}

/**
 * The part a library search hit places: its symbol, with the bundle's value
 * and footprint filled in; `null` for a hit without a symbol (a footprint).
 * `views` are the symbol's drawn units (unit 0 means common to all).
 */
export function specOf(
  hit: { symbol_id: string | null; footprint_id: string | null; value: string | null },
  views: { unit: number }[],
): PlaceSpec | null {
  if (!hit.symbol_id) return null;
  const properties: Record<string, string> = {};
  if (hit.value) properties.Value = hit.value;
  if (hit.footprint_id) properties.Footprint = hit.footprint_id;
  const units = new Set(views.map((v) => v.unit).filter((u) => u > 0)).size;
  return { libId: hit.symbol_id, units: Math.max(1, units), properties };
}
