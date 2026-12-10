import { describe, expect, it, vi } from 'vitest';
import type { Chunk, Scene, Target } from '../lib/ipc';
import { createSchematicStore, type SchematicDeps } from './schematic';

const chunk = (owner: string, x = 0): Chunk => ({
  owner,
  bbox: { min: [x, 0], max: [x + 10, 10] },
  prims: [{ k: 'line', a: [x, 0], b: [x + 10, 10], w: 1, role: 'wire' }],
});

const scene = (chunks: Chunk[]): Scene => ({
  bbox: { min: [0, 0], max: [100, 100] },
  chunks,
});

const sheets = {
  sheets: [
    { id: 'S', name: 'Root', page: 1, parent: null, depth: 0, frame: 'A4' },
    { id: 'T', name: 'Sub', page: 2, parent: 'S', depth: 1, frame: 'A4' },
  ],
};

function deps(handler: (id: string, params: Record<string, unknown>) => unknown) {
  const calls: [string, Record<string, unknown>][] = [];
  const d: SchematicDeps = {
    execute: vi.fn(async (id: string, params: object) => {
      calls.push([id, params as Record<string, unknown>]);
      return handler(id, params as Record<string, unknown>);
    }),
  };
  return { d, calls };
}

const ent = (id: string): Target => ({ kind: 'entity', id });

describe('schematic store', () => {
  it('loads a sheet with one scene call', async () => {
    const { d, calls } = deps(() => scene([chunk('frame:S'), chunk('w1'), chunk('w2')]));
    const s = createSchematicStore(d);
    await s.getState().loadSheet('S');
    expect(calls).toEqual([['sch_scene', { sheet: 'S' }]]);
    expect([...s.getState().chunks.keys()]).toEqual(['frame:S', 'w1', 'w2']);
    expect(s.getState().sheet).toBe('S');
  });

  it('apply_changed_refetches_only_owners', async () => {
    let next = scene([chunk('frame:S'), chunk('w1'), chunk('w2')]);
    const { d, calls } = deps(() => next);
    const s = createSchematicStore(d);
    await s.getState().loadSheet('S');
    const w2 = s.getState().chunks.get('w2');
    const version = s.getState().version;
    next = scene([chunk('w1', 50)]);
    await s.getState().applyChanged([ent('w1'), { kind: 'meta' }]);
    expect(calls[1]).toEqual(['sch_scene', { sheet: 'S', owners: ['w1'] }]);
    expect(s.getState().chunks.get('w1')!.bbox.min[0]).toBe(50);
    expect(s.getState().chunks.get('w2')).toBe(w2);
    expect(s.getState().version).toBeGreaterThan(version);
    // Nothing on this sheet changed: no call at all.
    await s.getState().applyChanged([{ kind: 'meta' }]);
    expect(calls).toHaveLength(2);
  });

  it('removed_entity_drops_chunk', async () => {
    let next = scene([chunk('frame:S'), chunk('w1'), chunk('w2')]);
    const { d } = deps(() => next);
    const s = createSchematicStore(d);
    await s.getState().loadSheet('S');
    s.getState().select(['w2', 'w1']);
    next = scene([]);
    await s.getState().applyChanged([ent('w2')]);
    expect(s.getState().chunks.has('w2')).toBe(false);
    expect([...s.getState().selection]).toEqual(['w1']);
  });

  it('a change of the sheet itself redraws its frame', async () => {
    let next = scene([chunk('frame:S'), chunk('w1')]);
    const { d, calls } = deps(() => next);
    const s = createSchematicStore(d);
    await s.getState().loadSheet('S');
    next = scene([chunk('frame:S', 7)]);
    await s.getState().applyChanged([ent('S')]);
    expect(calls[1]).toEqual(['sch_scene', { sheet: 'S', owners: ['S'] }]);
    expect(s.getState().chunks.get('frame:S')!.bbox.min[0]).toBe(7);
  });

  it('falls back to the root sheet when the shown sheet is gone', async () => {
    let gone = false;
    const { d } = deps((id, p) => {
      if (id === 'sch_list_sheets') return sheets;
      if (p.sheet === 'T' && gone) throw { code: 'not_found', message: 'no sheet T' };
      return scene([chunk(`frame:${String(p.sheet)}`)]);
    });
    const s = createSchematicStore(d);
    await s.getState().loadSheet('T');
    gone = true;
    await s.getState().applyChanged([ent('T')]);
    expect(s.getState().sheet).toBe('S');
    expect([...s.getState().chunks.keys()]).toEqual(['frame:S']);
  });

  it('opens the root sheet when none is given', async () => {
    const { d } = deps((id) => (id === 'sch_list_sheets' ? sheets : scene([chunk('frame:S')])));
    const s = createSchematicStore(d);
    await s.getState().loadSheet();
    expect(s.getState().sheet).toBe('S');
    expect(s.getState().sheets.map((x) => x.id)).toEqual(['S', 'T']);
  });

  it('a project without sheets shows nothing', async () => {
    const { d } = deps((id) => (id === 'sch_list_sheets' ? { sheets: [] } : scene([])));
    const s = createSchematicStore(d);
    await s.getState().loadSheet();
    expect(s.getState().sheet).toBeNull();
    expect(s.getState().chunks.size).toBe(0);
  });

  it('highlight expires', async () => {
    vi.useFakeTimers();
    const { d } = deps(() => scene([]));
    const s = createSchematicStore(d);
    s.getState().setHighlight(['a', 'b'], 3);
    expect([...s.getState().highlight]).toEqual(['a', 'b']);
    vi.advanceTimersByTime(3000);
    expect(s.getState().highlight.size).toBe(0);
    vi.useRealTimers();
  });

  it('the sheet list follows added and renamed sheets', async () => {
    let list = sheets;
    const { d, calls } = deps((id) => (id === 'sch_list_sheets' ? list : scene([chunk('w1')])));
    const s = createSchematicStore(d);
    await s.getState().loadSheet();
    const listCalls = () => calls.filter(([c]) => c === 'sch_list_sheets').length;
    // A wire on this sheet: the list stays.
    await s.getState().applyChanged([ent('w1')]);
    expect(listCalls()).toBe(1);
    // A sheet renamed: read again.
    list = { sheets: [sheets.sheets[0], { ...sheets.sheets[1], name: 'Power' }] };
    await s.getState().applyChanged([ent('T')]);
    expect(listCalls()).toBe(2);
    expect(s.getState().sheets[1].name).toBe('Power');
    // Something not on this sheet (a new sheet): read again.
    await s.getState().applyChanged([ent('U')]);
    expect(listCalls()).toBe(3);
  });

  it('the first edit of an empty project shows the sheet it made', async () => {
    let list: { sheets: unknown[] } = { sheets: [] };
    const { d } = deps((id) => (id === 'sch_list_sheets' ? list : scene([chunk('R1')])));
    const s = createSchematicStore(d);
    await s.getState().loadSheet();
    expect(s.getState().sheet).toBeNull();
    // Placing a part makes the root sheet.
    list = sheets;
    await s.getState().applyChanged([ent('S'), ent('R1')]);
    expect(s.getState().sheet).toBe('S');
    expect(s.getState().chunks.has('R1')).toBe(true);
  });

  it('agent_changes_flash', () => {
    vi.useFakeTimers();
    const { d } = deps(() => scene([]));
    const s = createSchematicStore(d);
    const agent = { kind: 'agent', session: 'Claude' } as const;
    s.getState().flashAgentChanges({ changed: [ent('w1'), ent('R1')], origin: agent, ok: true });
    expect([...s.getState().highlight].sort()).toEqual(['R1', 'w1']);
    vi.advanceTimersByTime(3000);
    expect(s.getState().highlight.size).toBe(0);
    // The person's own changes and failed commands do not flash.
    s.getState().flashAgentChanges({ changed: [ent('w1')], origin: { kind: 'human' }, ok: true });
    s.getState().flashAgentChanges({ changed: [ent('w1')], origin: agent, ok: false });
    expect(s.getState().highlight.size).toBe(0);
    vi.useRealTimers();
  });

  it('focus opens the sheet, selects and asks the canvas to look there', async () => {
    const { d, calls } = deps((id) => (id === 'sch_list_sheets' ? sheets : scene([chunk('R1')])));
    const s = createSchematicStore(d);
    await s.getState().loadSheet('S');
    await s.getState().focusOn({ sheet: 'T', at: [10, 20], objects: ['R1'] });
    const st = s.getState();
    expect(st.sheet).toBe('T');
    expect([...st.selection]).toEqual(['R1']);
    expect(st.focus?.at).toEqual([10, 20]);
    expect(calls.filter(([c]) => c === 'sch_scene').map(([, p]) => p.sheet)).toEqual(['S', 'T']);
  });

  it('clear forgets the sheet, selection and violations', async () => {
    const { d } = deps(() => scene([chunk('frame:S'), chunk('w1')]));
    const s = createSchematicStore(d);
    await s.getState().loadSheet('S');
    s.getState().select(['w1']);
    s.getState().clear();
    const st = s.getState();
    expect([st.sheet, st.chunks.size, st.selection.size, st.violations.length]).toEqual([
      null,
      0,
      0,
      0,
    ]);
  });
});
