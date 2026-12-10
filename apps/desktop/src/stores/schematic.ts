import { createStore, useStore } from 'zustand';
import {
  executeCommand,
  isCoreError,
  type Chunk,
  type Scene,
  type SheetInfo,
  type Target,
  type Violation,
} from '../lib/ipc';
import type { Tool, ToolArgs } from '../features/schematic/tools/controller';

export interface SchematicDeps {
  execute(id: string, params: object): Promise<unknown>;
}

export type { Tool, ToolArgs };

export interface SchematicState {
  /** The shown sheet; `null` while nothing is loaded or the project has no sheets. */
  sheet: string | null;
  sheets: SheetInfo[];
  /** Scene chunks of the shown sheet by owner, in scene order. */
  chunks: Map<string, Chunk>;
  /** Grows on every change of `chunks`: the canvas redraws when it moves. */
  version: number;
  selection: Set<string>;
  hover: string | null;
  tool: Tool;
  /** What the tool needs: the part to place, the label text, … */
  toolArgs: ToolArgs;
  violations: Violation[];
  /** Objects shown highlighted for a while (`view_highlight`, ERC). */
  highlight: Set<string>;

  /** Shows a sheet (the root sheet when none is given) with one scene call. */
  loadSheet(sheet?: string): Promise<void>;
  /** Redraws the objects a command changed; called on `state-changed`. */
  applyChanged(changed: Target[]): Promise<void>;
  /** Forgets everything shown (the project was closed or replaced). */
  clear(): void;
  select(ids: Iterable<string>): void;
  setHover(id: string | null): void;
  setTool(tool: Tool, args?: ToolArgs): void;
  setViolations(violations: Violation[]): void;
  setHighlight(ids: string[], seconds: number): void;
}

const frameOf = (sheet: string) => `frame:${sheet}`;

export function createSchematicStore(deps: SchematicDeps) {
  let highlightTimer: ReturnType<typeof setTimeout> | null = null;

  return createStore<SchematicState>()((set, get) => {
    const listSheets = async (): Promise<SheetInfo[]> => {
      const r = (await deps.execute('sch_list_sheets', {})) as { sheets: SheetInfo[] };
      return r.sheets;
    };

    const show = (sheet: string | null, scene: Scene | null, sheets?: SheetInfo[]) => {
      const chunks = new Map<string, Chunk>();
      for (const c of scene?.chunks ?? []) chunks.set(c.owner, c);
      const selection = new Set([...get().selection].filter((id) => chunks.has(id)));
      set((s) => ({
        sheet,
        chunks,
        selection,
        hover: null,
        version: s.version + 1,
        ...(sheets ? { sheets } : {}),
      }));
    };

    const loadSheet = async (sheet?: string) => {
      let sheets: SheetInfo[] | undefined;
      let want = sheet;
      if (want === undefined) {
        sheets = await listSheets();
        want = sheets.find((s) => s.parent === null)?.id ?? sheets[0]?.id;
        if (want === undefined) {
          show(null, null, sheets);
          return;
        }
      }
      const scene = (await deps.execute('sch_scene', { sheet: want })) as Scene;
      show(want, scene, sheets);
    };

    return {
      sheet: null,
      sheets: [],
      chunks: new Map(),
      version: 0,
      selection: new Set(),
      hover: null,
      tool: 'select',
      toolArgs: {},
      violations: [],
      highlight: new Set(),

      loadSheet,

      async applyChanged(changed) {
        const sheet = get().sheet;
        if (sheet === null) return;
        const owners = [...new Set(changed.flatMap((t) => (t.kind === 'entity' ? [t.id] : [])))];
        if (owners.length === 0) return;
        let scene: Scene;
        try {
          scene = (await deps.execute('sch_scene', { sheet, owners })) as Scene;
        } catch (e) {
          if (isCoreError(e) && e.code === 'not_found') {
            await loadSheet();
            return;
          }
          throw e;
        }
        // Another sheet was opened meanwhile: its scene is already current.
        if (get().sheet !== sheet) return;
        const chunks = new Map(get().chunks);
        const fresh = new Map(scene.chunks.map((c) => [c.owner, c]));
        for (const id of owners) {
          for (const owner of [id, frameOf(id)]) {
            if (!fresh.has(owner)) chunks.delete(owner);
          }
        }
        for (const [owner, c] of fresh) chunks.set(owner, c);
        const selection = new Set([...get().selection].filter((id) => chunks.has(id)));
        const hover = get().hover;
        set((s) => ({
          chunks,
          selection,
          hover: hover !== null && chunks.has(hover) ? hover : null,
          version: s.version + 1,
        }));
      },

      clear() {
        set((s) => ({
          sheet: null,
          sheets: [],
          chunks: new Map(),
          selection: new Set(),
          hover: null,
          violations: [],
          highlight: new Set(),
          version: s.version + 1,
        }));
      },

      select(ids) {
        set({ selection: new Set(ids) });
      },

      setHover(id) {
        if (get().hover !== id) set({ hover: id });
      },

      setTool(tool, args = {}) {
        set({ tool, toolArgs: args });
      },

      setViolations(violations) {
        set({ violations });
      },

      setHighlight(ids, seconds) {
        if (highlightTimer !== null) clearTimeout(highlightTimer);
        set({ highlight: new Set(ids) });
        highlightTimer = setTimeout(() => {
          highlightTimer = null;
          set({ highlight: new Set() });
        }, seconds * 1000);
      },
    };
  });
}

export const schematicStore = createSchematicStore({ execute: executeCommand });

export function useSchematic<T>(selector: (s: SchematicState) => T): T {
  return useStore(schematicStore, selector);
}
