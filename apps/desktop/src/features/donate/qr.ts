import QRCode from 'qrcode';

/** Side of a QR finder pattern ("eye"), in modules. */
export const FINDER = 7;
/** Side of one rounded data dot, in modules; the gap between dots is what is left of 1. */
export const DOT = 0.96;
export const DOT_INSET = (1 - DOT) / 2;
export const DOT_RADIUS = 0.22;

/** Where everything of a QR code goes, in modules (no quiet zone). */
export interface QrLayout {
  /** Modules per side. */
  size: number;
  /** Dark data modules outside the eyes and the hole, as [x, y]. */
  dots: [number, number][];
  /** Top-left corners of the three eyes. */
  finders: [number, number][];
  /** Centre square left empty for the coin, as module range [from, to). */
  hole: { from: number; to: number } | null;
}

/**
 * Lays out `text` as a QR code with level H error correction (up to 30% of it
 * may be lost) and an empty square in the middle for an icon. The hole is an
 * odd number of modules wide, about a fifth of the side, so the code still
 * reads.
 */
export function qrLayout(text: string): QrLayout {
  const { modules } = QRCode.create(text, { errorCorrectionLevel: 'H' });
  const size = modules.size;
  let side = Math.max(5, Math.round(size * 0.22));
  if (side % 2 === 0) side -= 1;
  const from = (size - side) / 2;
  const hole = { from, to: from + side };
  const finders: [number, number][] = [
    [0, 0],
    [size - FINDER, 0],
    [0, size - FINDER],
  ];
  const inEye = (x: number, y: number) =>
    finders.some(([fx, fy]) => x >= fx && x < fx + FINDER && y >= fy && y < fy + FINDER);
  const inHole = (x: number, y: number) =>
    x >= hole.from && x < hole.to && y >= hole.from && y < hole.to;
  const dots: [number, number][] = [];
  for (let y = 0; y < size; y++)
    for (let x = 0; x < size; x++)
      if (modules.get(y, x) && !inEye(x, y) && !inHole(x, y)) dots.push([x, y]);
  return { size, dots, finders, hole };
}
