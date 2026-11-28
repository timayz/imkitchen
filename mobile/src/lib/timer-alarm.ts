import { cancel, schedule } from 'sparkling-timer-alarm';

/**
 * The ring of a cooking timer, handed to the system (methods/timer-alarm):
 * an exact alarm and a notification on Android, a local notification on
 * iOS. It rings with the screen off, the app in the background or closed,
 * which a countdown in JS does not. A ring that could not be set is not
 * said: the countdown still shows on the screen.
 */

export interface TimerAlarm {
  /** One per recipe and step: setting it again moves the ring. */
  id: string;
  /** Epoch milliseconds. */
  at: number;
  title: string;
  body: string;
}

export function scheduleTimerAlarm(alarm: TimerAlarm): void {
  try {
    schedule(alarm, () => {});
  } catch {
    // A host without the method: nothing rings.
  }
}

/** Drops the ring to come, and silences the one that is ringing. */
export function cancelTimerAlarm(id: string): void {
  try {
    cancel({ id }, () => {});
  } catch {
    // A host without the method: nothing to drop.
  }
}
