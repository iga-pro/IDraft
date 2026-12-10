import { autoDetectRenderer, Container, type Renderer } from 'pixi.js';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Bbox } from '../../lib/ipc';
import { schematicStore, useSchematic } from '../../stores/schematic';
import type { Theme } from '../../theme/theme';
import { hitTest } from './hitTest';
import {
  applyViewport,
  createSceneGraph,
  drawOverlay,
  syncChunks,
  type SceneGraph,
} from './pixiScene';
import { SCH_THEMES } from './theme';
import { fit, pan, screenToWorld, zoomAt, type Viewport } from './viewport';

/** Pick distance on screen. */
const HIT_PX = 5;
/** One wheel notch (deltaY 100) zooms by about 1.25. */
const WHEEL_ZOOM = 1.0022;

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

function boxOf(chunks: Iterable<{ owner: string; bbox: Bbox }>, sheet: string | null): Bbox | null {
  let frame: Bbox | null = null;
  let all: Bbox | null = null;
  for (const c of chunks) {
    if (c.owner === `frame:${sheet}`) frame = c.bbox;
    all = all
      ? {
          min: [Math.min(all.min[0], c.bbox.min[0]), Math.min(all.min[1], c.bbox.min[1])],
          max: [Math.max(all.max[0], c.bbox.max[0]), Math.max(all.max[1], c.bbox.max[1])],
        }
      : c.bbox;
  }
  return frame ?? all;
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
 * click selects (Shift adds), Home fits the sheet.
 */
export function Canvas() {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const live = useRef<Live | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const theme = useDocumentTheme();
  const themeRef = useRef(theme);
  const sheet = useSchematic((s) => s.sheet);

  const redraw = () => {
    const l = live.current;
    if (!l || l.frame !== null) return;
    l.frame = requestAnimationFrame(() => {
      l.frame = null;
      const s = schematicStore.getState();
      applyViewport(l.graph, l.view);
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
        },
        SCH_THEMES[themeRef.current],
      );
      l.renderer.render(l.stage);
    });
  };

  const fitSheet = () => {
    const l = live.current;
    const el = host.current;
    if (!l || !el) return;
    const s = schematicStore.getState();
    const box = boxOf(s.chunks.values(), s.sheet);
    if (!box) return;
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
      let lastSheet: string | null = null;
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
  }, [theme]);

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
    const hit = hitTest(s.chunks.values(), screenToWorld(l.view, local(e)), HIT_PX, l.view.scale);
    if (e.shiftKey) {
      const next = new Set(s.selection);
      if (hit) {
        if (next.has(hit)) next.delete(hit);
        else next.add(hit);
      }
      s.select(next);
    } else {
      s.select(hit ? [hit] : []);
    }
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
    s.setHover(hitTest(s.chunks.values(), screenToWorld(l.view, local(e)), HIT_PX, l.view.scale));
  };

  const onPointerUp = () => {
    drag.current = null;
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Home') {
      e.preventDefault();
      fitSheet();
    } else if (e.key === 'Escape') {
      schematicStore.getState().select([]);
    }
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
      onPointerLeave={() => schematicStore.getState().setHover(null)}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={onKeyDown}
    >
      {failed && (
        <p className="absolute inset-0 flex items-center justify-center p-8 text-center text-[13px] text-ink-soft">
          {t('schematic.noRenderer', { detail: failed })}
        </p>
      )}
    </div>
  );
}
