import { describe, expect, it } from 'vitest';

import { formatClock, remainingSeconds } from './countdown.js';

describe('countdown', () => {
  it('counts a started second, and nothing past the deadline', () => {
    expect(remainingSeconds(10_000, 0)).toBe(10);
    expect(remainingSeconds(10_000, 9_001)).toBe(1);
    expect(remainingSeconds(10_000, 10_000)).toBe(0);
    expect(remainingSeconds(10_000, 60_000)).toBe(0);
  });

  it('reads as minutes and seconds, the minutes past the hour', () => {
    expect(formatClock(0)).toBe('00:00');
    expect(formatClock(65)).toBe('01:05');
    expect(formatClock(90 * 60)).toBe('90:00');
  });
});
