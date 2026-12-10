import { autoDetectRenderer, Container, Culler, type Renderer } from 'pixi.js';
// The window's content security policy forbids eval; Pixi then needs its
// eval-free shader and uniform code.
import 'pixi.js/unsafe-eval';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { executeCommand, isCoreError } from '../../lib/ipc';
import { schematicStore, useSchematic } from '../../stores/schematic';
import { useSettings } from '../../stores/settings';
import { pushToast } from '../../stores/toasts';
import type { Theme } from '../../theme/theme';
import { hitTest, pinEndAt } from './hitTest';
import { actionFor, keyOf, type Action } from './keymaps';
import { EDIT_FIELD_EVENT } from './PropertiesPanel';
import { childSheetOf, parentOf } from './SheetTree';
import { anchorOf, copyItems, pasteCommands, type Clip } from './tools/clipboard';
import {
  activeFor,
  isToolAction,
  selectionCommand,
  stepActive,
  type Active,
} from './tools/controller';
import { dragPreview, type AttachedEnd } from './tools/dragPreview';
import { runCommands, type RunDeps } from './tools/run';
import { snap, type Mm, type Overlay, type ToolEvent } from './tools/types';
import {
  applyViewport,
  createSceneGraph,
  drawOverlay,
  syncChunks,
  type SceneGraph,
} from './pixiScene';
import { SCH_THEMES } from './theme';
import {
  fit,
  pan,
  screenToWorld,
  sheetBox,
  worldToScreen,
  zoomAt,
  type Viewport,
} from './viewport';

/** Pick distance on screen. */
const HIT_PX = 5;
/** One wheel notch (deltaY 100) zooms by about 1.25. */
const WHEEL_ZOOM = 1.0022;
/** Nanometres per millimetre: the scene is in nm, commands take mm. */
const NM = 1_000_000;
/** Looking at a place (an ERC violation) zooms in at least this far, px/mm. */
const FOCUS_SCALE = 4;
/** A duplicate lands this far from the original. */
const DUPLICATE_OFFSET: Mm = [2.54, 2.54];

/** What Ctrl+C took, for Ctrl+V and Ctrl+D (inside IDraft only). */
let clip: Clip | null = null;

const runDeps: RunDeps = {
  execute: executeCommand,
  loadSheet: () => {
    const s = schematicStore.getState();
    return s.loadSheet(s.sheet ?? undefined);
  },
  toast: (t) => pushToast(t),
};

const send = (commands: Parameters<typeof runCommands>[0]) => void runCommands(commands, runDeps);

function currentTheme(): Theme {
  return document.documentElement.dataset.theme === 'dark' ? 'dark' : 'light';
}

/** Follows the `data-theme` attribute that `watchTheme` sets. */
function useDocumentTheme(): Theme {
  const [theme, setTheme] = useState<Theme>(currentTheme);
  useEffect(() => {
    const mo = new MutationObserver(() => setTheme(currentTheme()));
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    return () => mo.disconnect();
  }, []);
  return theme;
}

interface Live {
  renderer: Renderer;
  stage: Container;
  graph: SceneGraph;
  view: Viewport;
  /** Sheets already fitted once: switching back keeps the person's view. */
  views: Map<string, Viewport>;
  frame: number | null;
}

/**
 * The schematic sheet drawn with Pixi (WebGL, or the canvas renderer where
 * WebGL is missing). Wheel zooms at the cursor, middle or right drag pans,
 * click selects (Shift adds), Home fits the sheet. The tool in hand gets
 * the pointer and keys; actions that pick a tool go to `onToolAction`.
 */
export function Canvas({ onToolAction }: { onToolAction(a: Action): void }) {
  const { t } = useTranslation();
  const preset = useSettings((s) => s.schematicKeys);
  // The tool may have been picked while the canvas was hidden (Place on a card).
  const active = useRef<Active>(activeFor(schematicStore.getState()));
  const toolOverlay = useRef<Overlay[]>([]);
  /** Wire ends that follow the dragged objects, by the drag they belong to. */
  const attached = useRef<{ key: string; ends: AttachedEnd[] }>({ key: '', ends: [] });
  const cursor = useRef<Mm | null>(null);
  const [hints, setHints] = useState<{ x: number; y: number; text: string }[]>([]);
  const host = useRef<HTMLDivElement>(null);
  const live = useRef<Live | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const theme = useDocumentTheme();
  const themeRef = useRef(theme);
  const sheet = useSchematic((s) => s.sheet);

  /** The tool's overlay; a drag is drawn from the objects it moves. */
  const overlayNow = (): Overlay[] => {
    const a = active.current;
    if (a.kind !== 'select' || !a.state.drag) return toolOverlay.current;
    const d = a.state.drag;
    const key = `${d.ids.join(',')}|${d.detach}`;
    if (attached.current.key !== key) {
      attached.current = { key, ends: [] };
      // `move` leaves wires behind; a drag takes their ends along.
      if (!d.detach) {
        executeCommand<{ ends: AttachedEnd[] }>('sch_attached_wires', { ids: d.ids })
          .then((r) => {
            if (attached.current.key !== key) return;
            attached.current = { key, ends: r.ends };
            redraw();
          })
          .catch(() => {});
      }
    }
    return dragPreview(schematicStore.getState().chunks, d, attached.current.ends);
  };

  const redraw = () => {
    const l = live.current;
    if (!l || l.frame !== null) return;
    l.frame = requestAnimationFrame(() => {
      l.frame = null;
      const s = schematicStore.getState();
      applyViewport(l.graph, l.view);
      // The camera, for tests and tools that map sheet points to the screen.
      host.current?.setAttribute('data-view', `${l.view.x},${l.view.y},${l.view.scale}`);
      drawOverlay(
        l.graph,
        {
          chunks: s.chunks,
          selection: s.selection,
          hover: s.hover,
          highlight: s.highlight,
          violations: s.violations,
          sheet: s.sheet,
          scale: l.view.scale,
          tool: overlayNow(),
        },
        SCH_THEMES[themeRef.current],
      );
      // Draw only what is on the screen: zoomed in, most of a big sheet is not.
      Culler.shared.cull(
        l.stage,
        { x: 0, y: 0, width: l.renderer.screen.width, height: l.renderer.screen.height },
        false,
      );
      l.renderer.render(l.stage);
      const next = toolOverlay.current.flatMap((o) => {
        if (o.k !== 'text') return [];
        const [x, y] = worldToScreen(l.view, [o.at[0] * NM, o.at[1] * NM]);
        return [{ x, y, text: o.text }];
      });
      // Most frames have no text: keep the same array and skip a render.
      setHints((prev) => (prev.length === 0 && next.length === 0 ? prev : next));
    });
  };

  /** Feeds the tool in hand; sends what it asks for and draws what it shows. */
  const feed = (e: ToolEvent) => {
    const s = schematicStore.getState();
    let a = active.current;
    if (a.kind === 'select') {
      a = { kind: 'select', state: { ...a.state, selection: [...s.selection], sheet: s.sheet } };
    }
    const { active: next, step } = stepActive(a, e);
    active.current = next;
    toolOverlay.current = step.overlay;
    if (step.commands?.length) send(step.commands);
    if (step.done) s.setTool('select');
    redraw();
  };

  const fitSheet = () => {
    const l = live.current;
    const el = host.current;
    if (!l || !el) return;
    const s = schematicStore.getState();
    const box = sheetBox(s.chunks.values(), s.sheet);
    l.view = fit(box, el.clientWidth, el.clientHeight);
    if (s.sheet) l.views.set(s.sheet, l.view);
    redraw();
  };

  // Renderer, once.
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    let disposed = false;
    let unsubscribe = () => {};
    let ro: ResizeObserver | null = null;
    void (async () => {
      let renderer: Renderer;
      try {
        renderer = await autoDetectRenderer({
          preference: ['webgl', 'canvas'],
          width: Math.max(1, el.clientWidth),
          height: Math.max(1, el.clientHeight),
          resolution: window.devicePixelRatio || 1,
          autoDensity: true,
          antialias: true,
          backgroundAlpha: 0,
        });
      } catch (e) {
        setFailed(String(e));
        return;
      }
      if (disposed) {
        renderer.destroy();
        return;
      }
      const stage = new Container();
      const graph = createSceneGraph();
      stage.addChild(graph.root);
      el.appendChild(renderer.canvas);
      renderer.canvas.dataset.testid = 'schematic-canvas';
      const l: Live = {
        renderer,
        stage,
        graph,
        view: { x: 0, y: 0, scale: 1 },
        views: new Map(),
        frame: null,
      };
      live.current = l;

      let lastVersion = -1;
      // `undefined` until the first sync, so an empty project is fitted too.
      let lastSheet: string | null | undefined = undefined;
      const onStore = () => {
        const s = schematicStore.getState();
        if (s.version !== lastVersion) {
          lastVersion = s.version;
          syncChunks(graph, s.chunks, SCH_THEMES[themeRef.current]);
          if (s.sheet !== lastSheet) {
            lastSheet = s.sheet;
            const kept = s.sheet ? l.views.get(s.sheet) : undefined;
            if (kept) l.view = kept;
            else fitSheet();
          }
        }
        redraw();
      };
      unsubscribe = schematicStore.subscribe(onStore);
      onStore();

      ro = new ResizeObserver(() => {
        renderer.resize(Math.max(1, el.clientWidth), Math.max(1, el.clientHeight));
        redraw();
      });
      ro.observe(el);
    })();
    return () => {
      disposed = true;
      unsubscribe();
      ro?.disconnect();
      const l = live.current;
      if (l) {
        if (l.frame !== null) cancelAnimationFrame(l.frame);
        l.stage.destroy({ children: true });
        l.renderer.destroy(true);
        live.current = null;
      }
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Theme: every chunk is redrawn in the new colours.
  useEffect(() => {
    themeRef.current = theme;
    const l = live.current;
    if (!l) return;
    syncChunks(l.graph, schematicStore.getState().chunks, SCH_THEMES[theme], true);
    redraw();
    // `redraw` reads refs only: the first one is as good as any.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [theme]);

  // A new tool (or sheet) starts from a clean state.
  useEffect(
    () =>
      schematicStore.subscribe((s, prev) => {
        if (s.tool === prev.tool && s.toolArgs === prev.toolArgs && s.sheet === prev.sheet) return;
        active.current = activeFor(s);
        toolOverlay.current = [];
        redraw();
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );

  // Look at the place `focusOn` asks for (an ERC violation, …).
  useEffect(
    () =>
      schematicStore.subscribe((s, prev) => {
        const l = live.current;
        const el = host.current;
        if (!s.focus || s.focus === prev.focus || !l || !el) return;
        const scale = Math.max(l.view.scale, FOCUS_SCALE);
        const [x, y] = [s.focus.at[0] * NM, s.focus.at[1] * NM];
        l.view = {
          scale,
          x: x - (el.clientWidth / 2) * (NM / scale),
          y: y - (el.clientHeight / 2) * (NM / scale),
        };
        redraw();
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );

  // Remember the view per sheet.
  useEffect(() => {
    const l = live.current;
    return () => {
      if (l && sheet) l.views.set(sheet, l.view);
    };
  }, [sheet]);

  const local = (e: { clientX: number; clientY: number }): [number, number] => {
    const r = host.current!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };

  const drag = useRef<{ x: number; y: number } | null>(null);

  /** The pointer on the sheet: nanometres, and millimetres on the grid. */
  const pointer = (e: { clientX: number; clientY: number }) => {
    const world = screenToWorld(live.current!.view, local(e));
    const mm = snap([world[0] / NM, world[1] / NM]);
    return { world, mm };
  };

  const onWheel = (e: React.WheelEvent) => {
    const l = live.current;
    if (!l) return;
    l.view = zoomAt(l.view, local(e), Math.pow(WHEEL_ZOOM, -e.deltaY));
    redraw();
  };

  const onPointerDown = (e: React.PointerEvent) => {
    host.current?.focus();
    if (e.button === 1 || e.button === 2) {
      drag.current = { x: e.clientX, y: e.clientY };
      (e.target as Element).setPointerCapture?.(e.pointerId);
      e.preventDefault();
      return;
    }
    const l = live.current;
    if (e.button !== 0 || !l) return;
    const s = schematicStore.getState();
    const { world, mm } = pointer(e);
    if (e.altKey && s.sheet) {
      // Alt+click shows the whole net under the pointer, on every sheet.
      executeCommand('view_highlight', { at: { sheet: s.sheet, point: mm } }).catch(
        (err: unknown) => {
          if (!isCoreError(err) || err.code !== 'not_found') console.warn(err);
        },
      );
      return;
    }
    const hit = hitTest(s.chunks.values(), world, HIT_PX, l.view.scale);
    if (active.current.kind === 'select' && !(active.current.state.drag?.held ?? false)) {
      if (e.shiftKey) {
        const next = new Set(s.selection);
        if (hit) {
          if (next.has(hit)) next.delete(hit);
          else next.add(hit);
        }
        s.select(next);
        return;
      }
      // Pressing on a selected object keeps the selection: it is about to be dragged.
      if (!hit || !s.selection.has(hit)) s.select(hit ? [hit] : []);
    }
    (e.target as Element).setPointerCapture?.(e.pointerId);
    const pin = pinEndAt(s.chunks.values(), [mm[0] * NM, mm[1] * NM]);
    feed({ type: 'down', at: mm, hit, pin });
  };

  const onPointerMove = (e: React.PointerEvent) => {
    const l = live.current;
    if (!l) return;
    if (drag.current) {
      l.view = pan(l.view, e.clientX - drag.current.x, e.clientY - drag.current.y);
      drag.current = { x: e.clientX, y: e.clientY };
      redraw();
      return;
    }
    const s = schematicStore.getState();
    const { world, mm } = pointer(e);
    if (active.current.kind === 'select') {
      s.setHover(hitTest(s.chunks.values(), world, HIT_PX, l.view.scale));
    }
    const last = cursor.current;
    cursor.current = mm;
    if (!last || last[0] !== mm[0] || last[1] !== mm[1]) feed({ type: 'move', at: mm });
  };

  const onPointerUp = (e: React.PointerEvent) => {
    if (drag.current) {
      drag.current = null;
      return;
    }
    if (e.button === 0 && live.current) feed({ type: 'up', at: pointer(e).mm });
  };

  const onDoubleClick = (e: React.MouseEvent) => {
    const l = live.current;
    if (!l) return;
    const { world, mm } = pointer(e);
    if (active.current.kind !== 'select') {
      feed({ type: 'dblclick', at: mm });
      return;
    }
    // Double-clicking a sheet box opens the sheet inside it.
    const s = schematicStore.getState();
    const hit = hitTest(s.chunks.values(), world, HIT_PX, l.view.scale);
    if (!hit) return;
    executeCommand('sch_get', { id: hit })
      .then((got) => {
        const child = childSheetOf(got);
        if (child) return schematicStore.getState().loadSheet(child);
      })
      .catch((err: unknown) => console.warn(err));
  };

  const copy = async () => {
    const ids = [...schematicStore.getState().selection];
    if (!ids.length) return null;
    clip = await copyItems(ids, (id, params) => executeCommand(id, params));
    return clip;
  };

  const paste = (from: Clip | null, delta?: Mm) => {
    if (!from) return;
    const anchor = anchorOf(from);
    const at = cursor.current;
    const d: Mm =
      delta ?? (anchor && at ? snap([at[0] - anchor[0], at[1] - anchor[1]]) : DUPLICATE_OFFSET);
    send(pasteCommands(from, schematicStore.getState().sheet, d));
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    const s = schematicStore.getState();
    const key = keyOf(e);
    if (e.key === 'Home') {
      e.preventDefault();
      fitSheet();
      return;
    }
    if (e.key === 'Backspace' && !e.ctrlKey && !e.altKey) {
      // Up to the parent sheet.
      const parent = parentOf(s.sheets, s.sheet);
      if (parent) {
        e.preventDefault();
        void s.loadSheet(parent);
      }
      return;
    }
    if (e.key === 'F2') {
      e.preventDefault();
      window.dispatchEvent(new Event(EDIT_FIELD_EVENT));
      return;
    }
    if (key === 'Ctrl+C') {
      e.preventDefault();
      void copy();
      return;
    }
    if (key === 'Ctrl+V') {
      e.preventDefault();
      paste(clip);
      return;
    }
    const action = actionFor(preset, e);
    if (!action) return;
    e.preventDefault();
    if (action === 'add_symbol' || isToolAction(action)) {
      onToolAction(action);
      return;
    }
    if (action === 'duplicate') {
      void copy().then((c) => paste(c, DUPLICATE_OFFSET));
      return;
    }
    const a = active.current;
    if (a.kind === 'select') {
      const command = selectionCommand(action, [...s.selection]);
      if (command) {
        send([command]);
        return;
      }
      if (action === 'cancel' && !a.state.drag) {
        s.select([]);
        return;
      }
    }
    feed({ type: 'action', action });
  };

  return (
    <div
      ref={host}
      tabIndex={0}
      role="application"
      aria-label={t('schematic.canvas')}
      data-testid="schematic-host"
      className="relative min-h-0 flex-1 overflow-hidden bg-[var(--color-sch-background)] outline-none"
      onWheel={onWheel}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onDoubleClick={onDoubleClick}
      onPointerLeave={() => schematicStore.getState().setHover(null)}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={onKeyDown}
    >
      {hints.map((h, i) => (
        <span
          key={i}
          className="pointer-events-none absolute rounded bg-surface/90 px-1 text-[11px] text-ink"
          style={{ left: h.x + 10, top: h.y + 10 }}
        >
          {h.text}
        </span>
      ))}
      {failed && (
        <p className="absolute inset-0 flex items-center justify-center p-8 text-center text-[13px] text-ink-soft">
          {t('schematic.noRenderer', { detail: failed })}
        </p>
      )}
    </div>
  );
}
