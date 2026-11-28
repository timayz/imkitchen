/**
 * The arithmetic of the cooking timer. A timer is the time it rings at
 * (epoch ms), not a count of ticks: a JS thread that was slowed or suspended
 * shows the right time as soon as it runs again.
 */

/** Whole seconds left until `deadline`, never negative; a started second counts. */
export function remainingSeconds(deadline: number, now: number): number {
  return Math.max(0, Math.ceil((deadline - now) / 1000));
}

/** `mm:ss`, the minutes growing past 59: ninety minutes read `90:00`. */
export function formatClock(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  const mm = String(Math.floor(whole / 60)).padStart(2, '0');
  const ss = String(whole % 60).padStart(2, '0');
  return `${mm}:${ss}`;
}
