/** How long the integrity warning cannot be closed. */
export const CLOSE_DELAY_MS = 7000;

/** Whole seconds left before the close button unlocks (7 … 0). */
export function closeCountdown(startMs: number, nowMs: number): number {
  const left = CLOSE_DELAY_MS - Math.max(0, nowMs - startMs);
  return Math.max(0, Math.ceil(left / 1000));
}
