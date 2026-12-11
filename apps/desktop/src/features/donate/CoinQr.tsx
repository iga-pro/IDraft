import { useMemo } from 'react';
import type { DonationId } from '../../config/official';
import { DOT, DOT_INSET, DOT_RADIUS, FINDER, qrLayout } from './qr';

/** Data modules: near-black with the app's green cast, high contrast on white. */
const INK = '#15201a';

/**
 * Per coin: the badge colour, and a darker shade of it for the corner eyes so
 * scanners still find them easily.
 */
const COIN: Record<DonationId, { badge: string; eye: string }> = {
  btc: { badge: '#f7931a', eye: '#8f4c06' },
  eth: { badge: '#627eea', eye: '#2f42a0' },
  ton: { badge: '#0098ea', eye: '#005f93' },
};

/** Coin marks drawn in a unit box centred on 0,0 (white on the badge). */
function CoinMark({ id }: { id: DonationId }) {
  switch (id) {
    case 'btc':
      return (
        <g transform="rotate(14)" fill="#fff">
          <rect x={-0.2} y={-0.8} width={0.12} height={0.24} rx={0.04} />
          <rect x={0.06} y={-0.8} width={0.12} height={0.24} rx={0.04} />
          <rect x={-0.2} y={0.56} width={0.12} height={0.24} rx={0.04} />
          <rect x={0.06} y={0.56} width={0.12} height={0.24} rx={0.04} />
          <path
            fillRule="evenodd"
            d="M-0.42-0.6H0.14C0.42-0.6 0.56-0.46 0.56-0.26C0.56-0.12 0.48-0.02 0.36 0.02C0.52 0.06 0.62 0.18 0.62 0.34C0.62 0.56 0.46 0.62 0.18 0.62H-0.42ZM-0.2-0.4V-0.08H0.1C0.24-0.08 0.32-0.14 0.32-0.24C0.32-0.34 0.24-0.4 0.1-0.4ZM-0.2 0.1V0.42H0.14C0.3 0.42 0.38 0.36 0.38 0.26C0.38 0.16 0.3 0.1 0.14 0.1Z"
          />
        </g>
      );
    case 'eth':
      return (
        <g fill="#fff">
          <path d="M0-0.78L0.46 0.02L0 0.28L-0.46 0.02Z" />
          <path d="M0 0.38L0.46 0.12L0 0.78L-0.46 0.12Z" opacity={0.8} />
        </g>
      );
    case 'ton':
      return (
        <g
          fill="none"
          stroke="#fff"
          strokeWidth={0.14}
          strokeLinejoin="round"
          strokeLinecap="round"
        >
          <path d="M-0.5-0.44H0.5L0 0.62Z" />
          <path d="M0-0.44V0.62" />
        </g>
      );
  }
}

/** A frame of a rounded rectangle, as one even-odd path. */
function ring(x: number, y: number, outer: number, width: number, r: number) {
  const rr = (rx: number, ry: number, s: number, rad: number) =>
    `M${rx + rad} ${ry}H${rx + s - rad}A${rad} ${rad} 0 0 1 ${rx + s} ${ry + rad}` +
    `V${ry + s - rad}A${rad} ${rad} 0 0 1 ${rx + s - rad} ${ry + s}` +
    `H${rx + rad}A${rad} ${rad} 0 0 1 ${rx} ${ry + s - rad}` +
    `V${ry + rad}A${rad} ${rad} 0 0 1 ${rx + rad} ${ry}Z`;
  const inner = outer - width * 2;
  return rr(x, y, outer, r) + rr(x + width, y + width, inner, Math.max(0, r - width * 0.8));
}

/**
 * The address as a QR code with rounded modules, eyes in the coin's colour
 * and the coin's mark in the middle. Level H error correction keeps it
 * readable with the middle covered.
 */
export function CoinQr({ id, address }: { id: DonationId; address: string }) {
  const layout = useMemo(() => qrLayout(address), [address]);
  const { size, dots, finders, hole } = layout;
  const coin = COIN[id];
  const mid = size / 2;
  const plate = hole ? hole.to - hole.from : 0;
  return (
    <svg viewBox={`-1 -1 ${size + 2} ${size + 2}`} className="size-full" aria-hidden="true">
      <g fill={INK}>
        {dots.map(([x, y]) => (
          <rect
            key={y * size + x}
            x={x + DOT_INSET}
            y={y + DOT_INSET}
            width={DOT}
            height={DOT}
            rx={DOT_RADIUS}
          />
        ))}
      </g>
      {finders.map(([fx, fy]) => (
        <g key={`${fx}-${fy}`} fill={coin.eye}>
          <path fillRule="evenodd" d={ring(fx, fy, FINDER, 1, 2.2)} />
          <rect x={fx + 2} y={fy + 2} width={3} height={3} rx={1.1} />
        </g>
      ))}
      {hole && (
        <g transform={`translate(${mid} ${mid})`}>
          <circle r={plate / 2 - 0.2} fill={coin.badge} />
          <g transform={`scale(${plate / 2 - 1.1})`}>
            <CoinMark id={id} />
          </g>
        </g>
      )}
    </svg>
  );
}
