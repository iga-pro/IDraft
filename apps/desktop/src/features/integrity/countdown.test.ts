import { describe, expect, it } from 'vitest';
import { CLOSE_DELAY_MS, closeCountdown } from './countdown';

describe('closeCountdown', () => {
  it('lasts exactly 7 seconds', () => {
    expect(CLOSE_DELAY_MS).toBe(7000);
  });
  it.each([
    [0, 7],
    [1, 7],
    [999, 7],
    [1000, 6],
    [6000, 1],
    [6999, 1],
    [7000, 0],
    [9000, 0],
  ])('%i ms after opening → %i s left', (elapsed, left) => {
    expect(closeCountdown(1_000_000, 1_000_000 + elapsed)).toBe(left);
  });
  it('never goes negative or above 7 if the clock jumps', () => {
    expect(closeCountdown(5000, 1000)).toBe(7);
  });
});
