import { useTranslation } from 'react-i18next';
import type { Fill, Pt, View, ViewItem } from '../../lib/ipc';

export type PreviewKind = 'symbol' | 'footprint';

/** What an item is drawn as; decides its colour and paint order. */
type Paint = 'courtyard' | 'fab' | 'copper' | 'silk' | 'body' | 'pin' | 'label' | 'skip';

const COLOR: Record<Exclude<Paint, 'skip'>, string> = {
  courtyard: 'var(--color-pv-courtyard)',
  fab: 'var(--color-pv-fab)',
  copper: 'var(--color-pv-copper)',
  silk: 'var(--color-pv-silk)',
  body: 'var(--color-pv-body)',
  pin: 'var(--color-pv-pin)',
  label: 'var(--color-pv-label)',
};
const ORDER: Paint[] = ['courtyard', 'fab', 'copper', 'silk', 'body', 'pin', 'label'];

/** KiCad's default symbol line width (6 mil) for width 0. */
const DEFAULT_WIDTH = 0.1524;

const num = (n: number) => String(Math.round(n * 1000) / 1000);

/** SVG viewBox for `bbox` with a margin of 10 % of its larger side. */
export function viewBox(b: View['bbox']): string {
  const w = b[2] - b[0];
  const h = b[3] - b[1];
  const m = Math.max(w, h) * 0.1;
  return [b[0] - m, b[1] - m, w + 2 * m, h + 2 * m].map(num).join(' ');
}

/** SVG path of the circular arc from `start` through `mid` to `end` (y down). */
export function arcPath(start: Pt, mid: Pt, end: Pt): string {
  const [ax, ay] = start;
  const [bx, by] = mid;
  const [cx, cy] = end;
  const turn = (bx - ax) * (cy - by) - (by - ay) * (cx - bx);
  if (Math.abs(turn) < 1e-9) return `M ${num(ax)} ${num(ay)} L ${num(cx)} ${num(cy)}`;
  const d = 2 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
  const a2 = ax * ax + ay * ay;
  const b2 = bx * bx + by * by;
  const c2 = cx * cx + cy * cy;
  const ux = (a2 * (by - cy) + b2 * (cy - ay) + c2 * (ay - by)) / d;
  const uy = (a2 * (cx - bx) + b2 * (ax - cx) + c2 * (bx - ax)) / d;
  const r = Math.hypot(ax - ux, ay - uy);
  // The arc is the long way round when the centre is on the middle point's side of the chord.
  const side = (px: number, py: number) => (cx - ax) * (py - ay) - (cy - ay) * (px - ax);
  const large = Math.sign(side(bx, by)) === Math.sign(side(ux, uy)) ? 1 : 0;
  const sweep = turn > 0 ? 1 : 0;
  return `M ${num(ax)} ${num(ay)} A ${num(r)} ${num(r)} 0 ${large} ${sweep} ${num(cx)} ${num(cy)}`;
}

function paintOf(role: string, kind: PreviewKind, item: ViewItem): Paint {
  if (kind === 'symbol') {
    if (role === 'pin') return 'pin';
    if (role === 'text') return 'label';
    return 'body';
  }
  // Footprint texts are placeholders such as `REF**` or `${REFERENCE}`.
  if (item.type === 'text') return 'skip';
  if (item.type === 'pad' || /\.Cu$/.test(role)) return 'copper';
  if (/\.SilkS$/.test(role)) return 'silk';
  if (/\.CrtYd$/.test(role)) return 'courtyard';
  if (/\.Fab$/.test(role)) return 'fab';
  return 'skip';
}

function fillOf(fill: Fill, paint: Paint, color: string): string {
  if (fill === 'none') return 'none';
  if (fill === 'outline' || paint !== 'body') return color;
  return 'var(--color-pv-body-fill)';
}

function Item({ item, paint, kind }: { item: ViewItem; paint: Paint; kind: PreviewKind }) {
  const color = COLOR[paint as Exclude<Paint, 'skip'>];
  const w = (width: number) => (width > 0 ? width : kind === 'symbol' ? DEFAULT_WIDTH : 0.05);
  const common = {
    'data-role': paint,
    stroke: color,
    strokeLinecap: 'round' as const,
    strokeLinejoin: 'round' as const,
  };
  const dash = paint === 'courtyard' ? { strokeDasharray: '0.25 0.2' } : {};
  switch (item.type) {
    case 'line':
      return (
        <line
          {...common}
          {...dash}
          x1={item.a[0]}
          y1={item.a[1]}
          x2={item.b[0]}
          y2={item.b[1]}
          strokeWidth={w(item.width)}
        />
      );
    case 'rect':
      return (
        <rect
          {...common}
          {...dash}
          x={Math.min(item.a[0], item.b[0])}
          y={Math.min(item.a[1], item.b[1])}
          width={Math.abs(item.b[0] - item.a[0])}
          height={Math.abs(item.b[1] - item.a[1])}
          strokeWidth={w(item.width)}
          fill={fillOf(item.fill, paint, color)}
        />
      );
    case 'circle':
      return (
        <circle
          {...common}
          {...dash}
          cx={item.center[0]}
          cy={item.center[1]}
          r={item.radius}
          strokeWidth={w(item.width)}
          fill={fillOf(item.fill, paint, color)}
        />
      );
    case 'arc':
      return (
        <path
          {...common}
          {...dash}
          d={arcPath(item.start, item.mid, item.end)}
          strokeWidth={w(item.width)}
          fill="none"
        />
      );
    case 'poly': {
      const points = item.points.map((p) => `${num(p[0])},${num(p[1])}`).join(' ');
      return item.fill === 'none' ? (
        <polyline {...common} {...dash} points={points} strokeWidth={w(item.width)} fill="none" />
      ) : (
        <polygon
          {...common}
          {...dash}
          points={points}
          strokeWidth={w(item.width)}
          fill={fillOf(item.fill, paint, color)}
        />
      );
    }
    case 'text':
      return (
        <text
          data-role={paint}
          x={item.at[0]}
          y={item.at[1]}
          fontSize={item.size}
          fill={color}
          textAnchor="middle"
          dominantBaseline="central"
          transform={item.angle ? `rotate(${-item.angle} ${item.at[0]} ${item.at[1]})` : undefined}
        >
          {item.text}
        </text>
      );
    case 'pin':
      return <Pin item={item} />;
    case 'pad':
      return <Pad item={item} />;
  }
}

function Pin({ item }: { item: Extract<ViewItem, { type: 'pin' }> }) {
  const [ax, ay] = item.a;
  const [bx, by] = item.b;
  const len = Math.hypot(bx - ax, by - ay) || 1;
  const dx = (bx - ax) / len;
  const dy = (by - ay) / len;
  const horizontal = Math.abs(dx) >= Math.abs(dy);
  const mx = (ax + bx) / 2;
  const my = (ay + by) / 2;
  const size = 1;
  const nx = bx + dx * 0.5;
  const ny = by + dy * 0.5;
  return (
    <g data-role="pin">
      <line
        x1={ax}
        y1={ay}
        x2={bx}
        y2={by}
        stroke={COLOR.pin}
        strokeWidth={DEFAULT_WIDTH}
        strokeLinecap="round"
      />
      {item.number_visible &&
        (horizontal ? (
          <text x={mx} y={my - 0.35} fontSize={size} textAnchor="middle" fill={COLOR.label}>
            {item.number}
          </text>
        ) : (
          <text
            x={mx - 0.35}
            y={my}
            fontSize={size}
            textAnchor="middle"
            fill={COLOR.label}
            transform={`rotate(-90 ${mx - 0.35} ${my})`}
          >
            {item.number}
          </text>
        ))}
      {item.name_visible &&
        (horizontal ? (
          <text
            x={nx}
            y={ny}
            fontSize={size}
            textAnchor={dx > 0 ? 'start' : 'end'}
            dominantBaseline="central"
            fill={COLOR.body}
          >
            {item.name}
          </text>
        ) : (
          <text
            x={nx}
            y={ny}
            fontSize={size}
            textAnchor={dy < 0 ? 'start' : 'end'}
            dominantBaseline="central"
            fill={COLOR.body}
            transform={`rotate(-90 ${nx} ${ny})`}
          >
            {item.name}
          </text>
        ))}
    </g>
  );
}

function Pad({ item }: { item: Extract<ViewItem, { type: 'pad' }> }) {
  const [x, y] = item.at;
  const [w, h] = item.size;
  const min = Math.min(w, h);
  const rotate = item.angle ? `rotate(${-item.angle} ${x} ${y})` : undefined;
  const body =
    item.shape === 'circle' ? (
      <circle cx={x} cy={y} r={w / 2} fill={COLOR.copper} />
    ) : (
      <rect
        x={x - w / 2}
        y={y - h / 2}
        width={w}
        height={h}
        rx={item.shape === 'oval' ? min / 2 : item.shape === 'roundrect' ? min * 0.25 : 0}
        fill={COLOR.copper}
      />
    );
  return (
    <g data-role="copper" transform={rotate}>
      {body}
      {item.drill !== null && (
        <circle cx={x} cy={y} r={item.drill / 2} fill="var(--color-pv-hole)" />
      )}
      {item.number && min > 0.3 && (
        <text
          x={x}
          y={y}
          fontSize={Math.min(min * 0.55, 1.2)}
          textAnchor="middle"
          dominantBaseline="central"
          fill="var(--color-pv-board)"
          fillOpacity={0.7}
        >
          {item.number}
        </text>
      )}
    </g>
  );
}

/** Box around what is drawn, with stroke widths. */
export function drawnBBox(items: ViewItem[]): View['bbox'] {
  const b: View['bbox'] = [Infinity, Infinity, -Infinity, -Infinity];
  const add = (x: number, y: number, rx = 0, ry = rx) => {
    b[0] = Math.min(b[0], x - rx);
    b[1] = Math.min(b[1], y - ry);
    b[2] = Math.max(b[2], x + rx);
    b[3] = Math.max(b[3], y + ry);
  };
  for (const it of items) {
    switch (it.type) {
      case 'line':
      case 'rect':
        add(it.a[0], it.a[1], it.width / 2);
        add(it.b[0], it.b[1], it.width / 2);
        break;
      case 'circle':
        add(it.center[0], it.center[1], it.radius + it.width / 2);
        break;
      case 'arc':
        for (const p of [it.start, it.mid, it.end]) add(p[0], p[1], it.width / 2);
        break;
      case 'poly':
        for (const p of it.points) add(p[0], p[1], it.width / 2);
        break;
      case 'pad': {
        const r = (it.angle * Math.PI) / 180;
        const c = Math.abs(Math.cos(r));
        const sn = Math.abs(Math.sin(r));
        add(
          it.at[0],
          it.at[1],
          (it.size[0] * c + it.size[1] * sn) / 2,
          (it.size[0] * sn + it.size[1] * c) / 2,
        );
        break;
      }
      case 'pin':
        add(it.a[0], it.a[1]);
        add(it.b[0], it.b[1]);
        break;
      case 'text':
        add(it.at[0], it.at[1]);
        break;
    }
  }
  return b.every(Number.isFinite) ? b : [0, 0, 0, 0];
}

const isEmpty = (v: View) => v.items.length === 0 || v.bbox.every((n) => n === 0);

/** Draws a symbol on a schematic sheet or a footprint on a bare board. */
export function Preview({
  view,
  kind,
  testId,
  className = '',
}: {
  view: View;
  kind: PreviewKind;
  testId?: string;
  className?: string;
}) {
  const { t } = useTranslation();
  if (isEmpty(view)) {
    return (
      <div
        data-testid="preview-empty"
        className={`flex items-center justify-center text-xs text-ink-faint ${className}`}
      >
        {t('library.card.noPreview')}
      </div>
    );
  }
  const items = view.items
    .map((item) => ({ item, paint: paintOf(item.role, kind, item) }))
    .filter((x) => x.paint !== 'skip')
    .sort((a, b) => ORDER.indexOf(a.paint) - ORDER.indexOf(b.paint));
  return (
    <svg
      data-testid={testId}
      viewBox={viewBox(kind === 'footprint' ? drawnBBox(items.map((x) => x.item)) : view.bbox)}
      className={className}
      role="img"
      aria-label={t(kind === 'symbol' ? 'library.card.symbol' : 'library.card.footprint')}
      fontFamily="var(--font-sans)"
    >
      {items.map(({ item, paint }, i) => (
        <Item key={i} item={item} paint={paint} kind={kind} />
      ))}
    </svg>
  );
}
