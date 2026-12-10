// Copy and paste inside IDraft: copied objects are kept as the core stores
// them (`sch_get`) and pasted back with the add commands, shifted.
import type { Command, Mm } from './types';

type Get = (id: 'sch_get', params: { id: string }) => Promise<unknown>;

interface Got {
  type: string;
  entity: Record<string, unknown>;
}

export interface Clip {
  items: Got[];
  /** Library ids of the copied parts, by their library entity. */
  libs: Record<string, string>;
}

/** Fetches the selected objects (and the library ids of parts) for a paste. */
export async function copyItems(ids: string[], execute: Get): Promise<Clip> {
  const items: Got[] = [];
  const libs: Record<string, string> = {};
  for (const id of ids) {
    const got = (await execute('sch_get', { id })) as Got;
    items.push(got);
    const lib = got.entity.lib;
    if (got.type === 'symbol' && typeof lib === 'string' && !(lib in libs)) {
      const l = (await execute('sch_get', { id: lib })) as Got;
      libs[lib] = String(l.entity.lib_id);
    }
  }
  return { items, libs };
}

const add = (p: unknown, d: Mm): Mm => {
  const [x, y] = p as Mm;
  return [x + d[0], y + d[1]];
};

/** Where the clip is held: the first object's point (a paste puts it at the cursor). */
export function anchorOf(clip: Clip): Mm | null {
  const e = clip.items[0]?.entity;
  if (!e) return null;
  const t = e.transform as { at?: Mm } | undefined;
  return (t?.at ?? (e.at as Mm | undefined) ?? (e.a as Mm | undefined)) || null;
}

/** The add commands that put the clip on `sheet`, moved by `delta`. */
export function pasteCommands(clip: Clip, sheet: string | null, delta: Mm): Command[] {
  const on = sheet ? { sheet } : {};
  const out: Command[] = [];
  for (const { type, entity: e } of clip.items) {
    const rotation = (e.rot as number | undefined) ?? 0;
    switch (type) {
      case 'wire':
      case 'bus':
        out.push({
          id: type === 'bus' ? 'sch_add_bus' : 'sch_add_wire',
          params: { ...on, points: [add(e.a, delta), add(e.b, delta)] },
        });
        break;
      case 'junction':
      case 'no_connect':
        out.push({ id: `sch_add_${type}`, params: { ...on, at: add(e.at, delta) } });
        break;
      case 'bus_entry': {
        const [sx, sy] = e.size as Mm;
        const direction = `${sy < 0 ? 'up' : 'down'}_${sx < 0 ? 'left' : 'right'}`;
        out.push({ id: 'sch_add_bus_entry', params: { ...on, at: add(e.at, delta), direction } });
        break;
      }
      case 'label':
        out.push({
          id: 'sch_add_net_label',
          params: {
            ...on,
            kind: e.kind,
            text: e.text,
            at: add(e.at, delta),
            ...(rotation ? { rotation } : {}),
            ...(e.shape && e.kind !== 'local' ? { shape: e.shape } : {}),
          },
        });
        break;
      case 'text':
        out.push({
          id: 'sch_add_text',
          params: {
            ...on,
            text: e.text,
            at: add(e.at, delta),
            ...(rotation ? { rotation } : {}),
            ...(typeof e.size === 'number' ? { size: e.size } : {}),
          },
        });
        break;
      case 'symbol': {
        const t = e.transform as { at: Mm; rot?: number; mirror?: string };
        const fields = (e.fields as { key: string; value: string }[]) ?? [];
        const properties = Object.fromEntries(
          fields.filter((f) => f.key !== 'Reference').map((f) => [f.key, f.value]),
        );
        out.push({
          id: 'sch_add_symbol',
          params: {
            ...on,
            lib_id: clip.libs[e.lib as string],
            at: add(t.at, delta),
            rotation: t.rot ?? 0,
            ...(t.mirror && t.mirror !== 'none' ? { mirror: t.mirror } : {}),
            unit: e.unit,
            body_style: e.body_style,
            properties,
          },
        });
        break;
      }
      // Sheet boxes are not copied: a copy of a sheet is a project-level step.
    }
  }
  return out;
}
