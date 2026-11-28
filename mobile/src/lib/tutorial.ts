import { useEffect, useState } from '@lynx-js/react';

import {
  STEPS,
  type Step,
  type Tutorial,
  getTutorial,
  restartTutorial,
  skipTutorial,
} from './api/tutorial.js';

/**
 * The tutorial of the user as the api last said it, for the `main` bundle:
 * the shell shows the step they are at above every tab, and the settings
 * skip it and start it over. It is the api's alone (`lib/api/tutorial.ts`),
 * so nothing of it is kept on the device: it is read again each time it may
 * have moved, here or on another device, and an api that cannot be reached
 * leaves it as it was last read.
 *
 * A step is noted by the api a moment after the command that does it: what
 * follows a command reads again a little later (`followTutorial`).
 */

/** How long after a command the tutorial is read again, and once more. */
const SETTLE_MS = [1500, 4000];

// `null` until the api answered.
let held: Tutorial | null = null;
// Only the last thing asked is held: an answer that comes late is dropped.
let turn = 0;
let timers: ReturnType<typeof setTimeout>[] = [];
const listeners = new Set<(tutorial: Tutorial | null) => void>();

function said(tutorial: Tutorial | null): string {
  return JSON.stringify(tutorial);
}

function hold(tutorial: Tutorial | null): void {
  if (said(tutorial) === said(held)) return;
  held = tutorial;
  listeners.forEach((listener) => listener(tutorial));
}

function stopFollowing(): void {
  // One at a time: the Lynx `clearTimeout` refuses what `forEach` adds.
  timers.forEach((timer) => clearTimeout(timer));
  timers = [];
}

/** The step the user is at: none once they skipped it or did them all. */
export function currentStep(tutorial: Tutorial): Step | undefined {
  if (tutorial.skipped) return undefined;
  return tutorial.steps.find((progress) => !progress.completed)?.step;
}

/** Where `step` is among the steps, from 1. */
export function stepNumber(step: Step): number {
  return STEPS.indexOf(step) + 1;
}

/** Reads the tutorial again; it stays as it was when the api does not answer. */
export async function refreshTutorial(): Promise<void> {
  const asked = ++turn;
  try {
    const read = await getTutorial();
    // Something that answers in the place of the api says no tutorial.
    if (asked === turn && Array.isArray(read?.steps)) hold(read);
  } catch {
    // Read again the next time it may have moved.
  }
}

/**
 * Reads the tutorial again once the api has had the time to note a step,
 * and once more should it be late: called when a command of the user went
 * through. Nothing is asked once the tutorial is skipped or done, which no
 * command but its own changes, nor once it has moved.
 */
export function followTutorial(): void {
  stopFollowing();
  if (held !== null && (held.skipped || held.completed)) return;
  const before = said(held);
  timers = SETTLE_MS.map((ms) =>
    setTimeout(() => {
      if (said(held) === before) void refreshTutorial();
    }, ms)
  );
}

/** Skips the tutorial, on every device: the steps done stay done. */
export async function skip(): Promise<void> {
  await skipTutorial();
  turn++;
  if (held !== null) hold({ ...held, skipped: true });
}

/** Starts the tutorial over, on every device. */
export async function restart(): Promise<void> {
  await restartTutorial();
  turn++;
  hold({
    steps: STEPS.map((step) => ({ step, completed: false })),
    skipped: false,
    completed: false,
  });
}

/** Forgets the tutorial: whoever signs in next has their own. */
export function forgetTutorial(): void {
  stopFollowing();
  turn++;
  hold(null);
}

/** Calls `listener` each time the tutorial held changes. */
export function onTutorialChange(listener: (tutorial: Tutorial | null) => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

/** The tutorial as the api last said it, `null` until it did. */
export function useTutorial(): Tutorial | null {
  const [tutorial, setTutorial] = useState(held);

  useEffect(() => {
    // It may have been read between the first render and now.
    setTutorial(held);
    return onTutorialChange(setTutorial);
  }, []);

  return tutorial;
}
