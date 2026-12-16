import { allow, cancel, schedule } from 'sparkling-timer-alarm';

/**
 * The ring of a cooking timer, handed to the system (methods/timer-alarm):
 * an exact alarm and a notification on Android, a local notification on
 * iOS. It rings with the screen off, the app in the background or closed,
 * which a countdown in JS does not. A ring that could not be set is not
 * said: the countdown still shows on the screen.
 *
 * From Android 14 on, an alarm that rings on time is the person's to allow
 * in the settings of the system. Until they do the ring is still set, and
 * may be a few minutes late on a phone that sleeps: `late` says so, and
 * `allowTimerAlarms` shows them the setting.
 */

export interface TimerAlarm {
  /** One per recipe and step: setting it again moves the ring. */
  id: string;
  /** Epoch milliseconds. */
  at: number;
  title: string;
  body: string;
}

/**
 * Has the system ring `alarm`. `late` is told whether it may ring late: the
 * ring was set, and not as one the system holds itself to.
 */
export function scheduleTimerAlarm(alarm: TimerAlarm, late?: (late: boolean) => void): void {
  try {
    schedule(alarm, (set) => late?.(set.code === 1 && set.scheduled && !set.exact));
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

/**
 * Shows the person where the app is let set alarms that ring on time
 * (Android). Whether they allowed it is what the next ring that is set says.
 */
export function allowTimerAlarms(): void {
  try {
    allow(() => {});
  } catch {
    // A host without the method: nothing to allow.
  }
}
