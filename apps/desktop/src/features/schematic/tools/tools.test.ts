import { describe, expect, it } from 'vitest';
import { labelStart, labelStep, nextLabel } from './label';
import { placeStart, placeStep, specOf } from './place';
import { selectStart, selectStep } from './select';
import type { Mm, ToolEvent } from './types';
import { wireStart, wireStep } from './wire';

const down = (at: Mm, pin = false, hit: string | null = null): ToolEvent => ({
  type: 'down',
  at,
  hit,
  pin,
});
const move = (at: Mm): ToolEvent => ({ type: 'move', at });
const up = (at: Mm): ToolEvent => ({ type: 'up', at });

function run<S>(step: (s: S, e: ToolEvent) => { state: S }, s: S, events: ToolEvent[]) {
  let state = s;
  let last: ReturnType<typeof step> & { commands?: unknown; done?: boolean } = { state };
  for (const e of events) {
    last = step(state, e);
    state = last.state;
  }
  return last as { state: S; commands?: { id: string; params: Record<string, unknown> }[] };
}

describe('wire tool', () => {
  it('wire_tool_makes_l_segments_and_posture_toggles', () => {
    let s = wireStart('S1');
    s = wireStep(s, down([0, 0])).state;
    const h = wireStep(s, move([10, 5]));
    expect(h.overlay).toEqual([
      { k: 'line', a: [0, 0], b: [10, 0] },
      { k: 'line', a: [10, 0], b: [10, 5] },
    ]);
    s = wireStep(h.state, { type: 'action', action: 'posture' }).state;
    const v = wireStep(s, move([10, 5]));
    expect(v.overlay[0]).toEqual({ k: 'line', a: [0, 0], b: [0, 5] });
    const end = run(wireStep, v.state, [down([10, 5]), { type: 'dblclick', at: [10, 5] }]);
    expect(end.commands).toEqual([
      {
        id: 'sch_add_wire',
        params: {
          sheet: 'S1',
          points: [
            [0, 0],
            [0, 5],
            [10, 5],
          ],
        },
      },
    ]);
  });

  it('wire_tool_ends_on_pin', () => {
    const r = run(wireStep, wireStart(null, true), [down([0, 0]), down([5, 0], true)]);
    expect(r.commands).toEqual([
      {
        id: 'sch_add_bus',
        params: {
          points: [
            [0, 0],
            [5, 0],
          ],
        },
      },
    ]);
    expect(r.state.points).toEqual([]);
  });

  it('escape_cancels_gesture', () => {
    const drawing = run(wireStep, wireStart(null), [down([0, 0]), move([5, 5])]);
    const c = wireStep(drawing.state, { type: 'action', action: 'cancel' });
    expect(c.commands).toBeUndefined();
    expect(c.done).toBeFalsy();
    expect(c.state.points).toEqual([]);
    // A second Escape leaves the tool.
    expect(wireStep(c.state, { type: 'action', action: 'cancel' }).done).toBe(true);

    const dragging = run(selectStep, selectStart(['W1'], 'S1'), [
      down([0, 0], false, 'W1'),
      move([5, 0]),
    ]);
    const d = selectStep(dragging.state, { type: 'action', action: 'cancel' });
    expect(d.state.drag).toBeNull();
    expect(selectStep(d.state, up([5, 0])).commands).toBeUndefined();
  });
});

describe('select tool', () => {
  it('drag_sends_one_move', () => {
    const r = run(selectStep, selectStart(['R1', 'W1'], 'S1'), [
      down([10, 10], false, 'R1'),
      move([11.27, 10]),
      move([12.54, 12.54]),
      up([12.54, 12.54]),
    ]);
    expect(r.commands).toHaveLength(1);
    expect(r.commands![0].id).toBe('sch_move');
    expect(r.commands![0].params.ids).toEqual(['R1', 'W1']);
    const [dx, dy] = r.commands![0].params.delta as Mm;
    expect(dx).toBeCloseTo(2.54);
    expect(dy).toBeCloseTo(2.54);
    expect(r.commands![0].params.detach).toBe(false);
    // A click without moving moves nothing.
    const click = run(selectStep, selectStart(['R1'], 'S1'), [
      down([10, 10], false, 'R1'),
      up([10, 10]),
    ]);
    expect(click.commands).toBeUndefined();
  });

  it('drags an unselected object alone', () => {
    const r = run(selectStep, selectStart(['R1'], 'S1'), [
      down([0, 0], false, 'R2'),
      move([1.27, 0]),
      up([1.27, 0]),
    ]);
    expect(r.commands![0].params.ids).toEqual(['R2']);
  });
});

describe('place tool', () => {
  it('place_bundle_fills_value_and_footprint', () => {
    const s = placeStart('S1', {
      libId: 'Device:R',
      units: 1,
      properties: { Value: '10k', Footprint: 'Resistor_SMD:R_0603_1608Metric' },
    });
    const r = placeStep(s, down([25.4, 25.4]));
    expect(r.commands).toEqual([
      {
        id: 'sch_add_symbol',
        params: {
          sheet: 'S1',
          lib_id: 'Device:R',
          at: [25.4, 25.4],
          rotation: 0,
          properties: { Value: '10k', Footprint: 'Resistor_SMD:R_0603_1608Metric' },
        },
      },
    ]);
  });

  it('a library hit becomes a part with its bundle and unit count', () => {
    const hit = {
      symbol_id: 'Device:R',
      footprint_id: 'Resistor_SMD:R_0603_1608Metric',
      value: '10k',
    };
    expect(specOf(hit, [{ unit: 1 }])).toEqual({
      libId: 'Device:R',
      units: 1,
      properties: { Value: '10k', Footprint: 'Resistor_SMD:R_0603_1608Metric' },
    });
    expect(
      specOf({ symbol_id: 'Amp:LM358', footprint_id: null, value: null }, [
        { unit: 1 },
        { unit: 2 },
        { unit: 3 },
        { unit: 3 },
      ]),
    ).toEqual({ libId: 'Amp:LM358', units: 3, properties: {} });
    expect(specOf({ symbol_id: null, footprint_id: 'X:Y', value: null }, [])).toBeNull();
  });

  it('multi_unit_next_click_next_unit', () => {
    let s = placeStart(null, { libId: 'Amplifier_Operational:LM358', units: 3, properties: {} });
    const units: unknown[] = [];
    for (let i = 0; i < 4; i++) {
      const r = placeStep(s, down([i * 10, 0]));
      units.push(r.commands![0].params.unit);
      s = r.state;
    }
    // After the last unit the next click starts a new part.
    expect(units).toEqual([1, 2, 3, 1]);
  });

  it('rotates the part before it is placed', () => {
    let s = placeStart(null, { libId: 'Device:R', units: 1, properties: {} });
    s = placeStep(s, { type: 'action', action: 'rotate' }).state;
    expect(placeStep(s, down([0, 0])).commands![0].params.rotation).toBe(90);
  });
});

describe('label tool', () => {
  it('label_auto_increment', () => {
    let s = labelStart('S1', 'local', 'D0');
    const texts: unknown[] = [];
    for (const at of [
      [0, 0],
      [0, 2.54],
      [0, 5.08],
    ] as Mm[]) {
      const r = labelStep(s, down(at));
      texts.push(r.commands![0].params.text);
      expect(r.commands![0]).toMatchObject({
        id: 'sch_add_net_label',
        params: { sheet: 'S1', kind: 'local', at },
      });
      s = r.state;
    }
    expect(texts).toEqual(['D0', 'D1', 'D2']);
  });

  it('next_label matches the core rule', () => {
    expect(nextLabel('D0')).toBe('D1');
    expect(nextLabel('A9')).toBe('A10');
    expect(nextLabel('D09')).toBe('D10');
    expect(nextLabel('R1_2')).toBe('R1_3');
    expect(nextLabel('CLK')).toBe('CLK');
    expect(nextLabel('D[0..7]')).toBe('D[0..7]');
  });
});
