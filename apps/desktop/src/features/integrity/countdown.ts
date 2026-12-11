import { useEffect, useState } from 'react';

/** How long the integrity warning cannot be closed. */
export const CLOSE_DELAY_MS = 7000;

/** Whole seconds left before the close button unlocks (`delayMs` … 0). */
export function closeCountdown(startMs: number, nowMs: number, delayMs = CLOSE_DELAY_MS): number {
  const left = delayMs - Math.max(0, nowMs - startMs);
  return Math.max(0, Math.ceil(left / 1000));
}

/**
 * Seconds left before a dialog may be closed, counted from the moment the
 * calling component mounts. 0 means it can be closed now.
 */
export function useCloseCountdown(delayMs: number): number {
  const [openedAt] = useState(() => Date.now());
  const [left, setLeft] = useState(() => closeCountdown(openedAt, Date.now(), delayMs));

  useEffect(() => {
    if (delayMs <= 0) return;
    const timer = setInterval(() => {
      const l = closeCountdown(openedAt, Date.now(), delayMs);
      setLeft(l);
      if (l === 0) clearInterval(timer);
    }, 200);
    const done = setTimeout(() => setLeft(0), delayMs - (Date.now() - openedAt));
    return () => {
      clearInterval(timer);
      clearTimeout(done);
    };
  }, [openedAt, delayMs]);

  return left;
}
