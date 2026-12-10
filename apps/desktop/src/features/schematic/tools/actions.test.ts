import { describe, expect, it, vi } from 'vitest';
import { anchorOf, copyItems, pasteCommands, type Clip } from './clipboard';
import { activeFor, selectionCommand, startTool, textNeeded } from './controller';
import { runCommands } from './run';
import { simpleStart, simpleStep } from './simple';
import type { Command, ToolEvent } from './types';

const busy = { code: 'busy', message: 'an agent holds a transaction' };

function deps(fail?: (id: string) => unknown) {
  const calls: string[] = [];
  return {
    calls,
    execute: vi.fn(async (id: string) => {
      calls.push(id);
      const err = fail?.(id);
      if (err) throw err;
      return {};
    }),
    loadSheet: vi.fn(async () => {}),
    toast: vi.fn(),
  };
}

const move: Command = { id: 'sch_move', params: { ids: ['R1'], delta: [1.27, 0], detach: false } };

describe('running commands', () => {
  it('drag_busy_reloads_sheet', async () => {
    const d = deps((id) => (id === 'sch_move' ? busy : null));
    expect(await runCommands([move], d)).toBe(false);
    expect(d.toast).toHaveBeenCalledWith(expect.objectContaining({ key: 'schematic.busy' }));
    // The dragged objects snap back: the sheet is drawn again from the core.
    expect(d.loadSheet).toHaveBeenCalledTimes(1);
  });

  it('runs one command without a transaction', async () => {
    const d = deps();
    expect(await runCommands([move], d)).toBe(true);
    expect(d.calls).toEqual(['sch_move']);
  });

  it('rolls back a group when one command fails', async () => {
    const d = deps((id) =>
      id === 'sch_add_wire' ? { code: 'invalid_params', message: 'bad' } : null,
    );
    const ok = await runCommands(
      [
        { id: 'sch_add_junction', params: {} },
        { id: 'sch_add_wire', params: {} },
      ],
      d,
    );
    expect(ok).toBe(false);
    expect(d.calls).toEqual([
      'begin_transaction',
      'sch_add_junction',
      'sch_add_wire',
      'rollback_transaction',
    ]);
    expect(d.toast).toHaveBeenCalledWith(
      expect.objectContaining({ key: 'schematic.commandFailed', detail: 'bad' }),
    );
  });
});

describe('clipboard', () => {
  const entities: Record<string, unknown> = {
    W1: { type: 'wire', entity: { type: 'wire', sheet: 'S1', a: [0, 0], b: [5.08, 0] } },
    R1: {
      type: 'symbol',
      entity: {
        type: 'symbol',
        sheet: 'S1',
        lib: 'L1',
        unit: 2,
        body_style: 1,
        transform: { at: [10, 10], rot: 90, mirror: 'y' },
        fields: [
          { key: 'Reference', value: 'U1' },
          { key: 'Value', value: 'LM358' },
        ],
      },
    },
    L1: { type: 'lib_symbol', entity: { type: 'lib_symbol', lib_id: 'Amp:LM358' } },
    N1: {
      type: 'label',
      entity: { type: 'label', sheet: 'S1', kind: 'global', text: 'SDA', at: [1, 2], rot: 180 },
    },
  };
  const get = vi.fn(async (_id: string, p: { id: string }) => entities[p.id]);

  it('paste_is_one_undo_step', async () => {
    const clip: Clip = await copyItems(['W1', 'R1', 'N1'], get);
    const cmds = pasteCommands(clip, 'S2', [2.54, 2.54]);
    expect(cmds).toEqual([
      {
        id: 'sch_add_wire',
        params: {
          sheet: 'S2',
          points: [
            [2.54, 2.54],
            [7.62, 2.54],
          ],
        },
      },
      {
        id: 'sch_add_symbol',
        params: {
          sheet: 'S2',
          lib_id: 'Amp:LM358',
          at: [12.54, 12.54],
          rotation: 90,
          mirror: 'y',
          unit: 2,
          body_style: 1,
          // A copy is a new part: it gets its number when annotated.
          properties: { Value: 'LM358' },
        },
      },
      {
        id: 'sch_add_net_label',
        params: { sheet: 'S2', kind: 'global', text: 'SDA', at: [3.54, 4.54], rotation: 180 },
      },
    ]);
    expect(anchorOf(clip)).toEqual([0, 0]);
    const d = deps();
    await runCommands(cmds, d);
    expect(d.calls[0]).toBe('begin_transaction');
    expect(d.calls[d.calls.length - 1]).toBe('commit_transaction');
  });
});

describe('controller', () => {
  it('starts the tool an action names, asking for text where one is needed', () => {
    expect(startTool('wire', {}, 'S1', []).kind).toBe('wire');
    expect(startTool('bus', {}, 'S1', [])).toMatchObject({ kind: 'wire', state: { bus: true } });
    expect(startTool('global_label', { text: 'SDA' }, 'S1', [])).toMatchObject({
      kind: 'label',
      state: { kind: 'global', text: 'SDA' },
    });
    expect(startTool('junction', {}, null, []).kind).toBe('simple');
    expect(textNeeded('label')).toBe(true);
    expect(textNeeded('power')).toBe(true);
    expect(textNeeded('wire')).toBe(false);
  });

  it('turns key actions on a selection into commands', () => {
    expect(selectionCommand('rotate', ['R1'])).toEqual({
      id: 'sch_rotate',
      params: { ids: ['R1'], angle: 90 },
    });
    expect(selectionCommand('mirror_x', ['R1'])?.params).toEqual({ ids: ['R1'], axis: 'x' });
    expect(selectionCommand('delete', ['R1', 'W1'])?.id).toBe('sch_delete');
    expect(selectionCommand('delete', [])).toBeNull();
  });
});

describe('canvas start', () => {
  it('canvas_starts_with_the_store_tool', () => {
    // A tool picked while the canvas was not shown (Place on a library card)
    // is the one the canvas starts with.
    const place = { libId: 'Device:R', units: 1, properties: {} };
    const a = activeFor({
      tool: 'place',
      toolArgs: { place },
      sheet: 'S',
      selection: new Set(['x']),
    });
    expect(a.kind).toBe('place');
    expect(
      activeFor({ tool: 'select', toolArgs: {}, sheet: null, selection: new Set() }).kind,
    ).toBe('select');
  });
});

describe('one-click tools', () => {
  const down = (at: [number, number]): ToolEvent => ({ type: 'down', at, hit: null, pin: false });

  it('puts one object down per click', () => {
    const c = (tool: Parameters<typeof simpleStart>[1], text?: string) =>
      simpleStep(simpleStart('S1', tool, text), down([5.08, 2.54])).commands![0];
    expect(c('junction')).toEqual({
      id: 'sch_add_junction',
      params: { sheet: 'S1', at: [5.08, 2.54] },
    });
    expect(c('no_connect').id).toBe('sch_add_no_connect');
    expect(c('text', 'Note')).toEqual({
      id: 'sch_add_text',
      params: { sheet: 'S1', at: [5.08, 2.54], text: 'Note' },
    });
    expect(c('power', 'GND')).toEqual({
      id: 'sch_add_power',
      params: { sheet: 'S1', at: [5.08, 2.54], name: 'GND' },
    });
    expect(c('bus_entry')).toEqual({
      id: 'sch_add_bus_entry',
      params: { sheet: 'S1', at: [5.08, 2.54], direction: 'down_right' },
    });
  });

  it('puts a sheet box down under the shown sheet', () => {
    const r = simpleStep(simpleStart('S1', 'sheet', 'Power'), down([50.8, 50.8]));
    expect(r.commands).toEqual([
      { id: 'sch_add_sheet', params: { parent: 'S1', at: [50.8, 50.8], name: 'Power' } },
    ]);
  });

  it('rotate turns the bus entry', () => {
    let s = simpleStart(null, 'bus_entry');
    s = simpleStep(s, { type: 'action', action: 'rotate' }).state;
    expect(simpleStep(s, down([0, 0])).commands![0].params.direction).toBe('down_left');
  });
});
