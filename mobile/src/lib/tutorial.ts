import { useEffect, useState } from '@lynx-js/react';

import { STEPS, type Step, type Tutorial, getTutorial } from './api/tutorial.js';
import { type Changed, lastChange } from './changes.js';
import { STALE_MS } from './lifecycle.js';
import { keepRead, keptRead } from './reads.js';
import { overTutorial, waitingWrites } from './waiting.js';
import { afterWrites, say } from './writes.js';

/**
 * The tutorial of the user as the api last said it, for the `main` bundle:
 * the shell shows the step they are at above every tab, and the settings
 * skip it and start it over. It is the api's (`lib/api/tutorial.ts`): it is
 * read again each time it may have moved, here or on another device, and
 * kept on the device as the api last said it (`lib/reads.ts`), to be shown
 * until it answers and while it cannot be reached. Skipped or started over
 * without a connection, it is shown so at once and the api told later
 * (`lib/writes.ts`).
 *
 * A step is noted by the api a moment after the command that does it: what
 * follows a command reads again a little later (`followTutorial`). Back in
 * front it is read once (`tutorialShown`), and a little later only when a
 * screen pushed on top wrote what the step the user is at asks for.
 */

/** How long after a command the tutorial is read again, and once more. */
const SETTLE_MS = [1500, 4000];

/** What a screen pushed on top leaves a mark about when it does a step. */
const MARKS: Partial<Record<Step, Changed>> = { recipe: 'recipes', plat: 'plats', list: 'list' };

// `null` until the api answered.
let held: Tutorial | null = null;
// When the api last said it.
let readAt = 0;
// The marks the other screens had left when they were last looked at.
let seen: Partial<Record<Changed, string>> = {};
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

/**
 * Reads the tutorial again; it stays as it was when the api does not
 * answer, and is the one the device keeps until the api said one.
 */
export async function refreshTutorial(): Promise<void> {
  const asked = ++turn;
  if (held === null) {
    const kept = await keptRead<Tutorial>('tutorial');
    const waiting = await waitingWrites();
    if (asked === turn && held === null && Array.isArray(kept?.steps)) {
      hold(overTutorial(kept, waiting));
    }
  }
  try {
    const read = await afterWrites(getTutorial);
    // Something that answers in the place of the api says no tutorial.
    if (asked !== turn || !Array.isArray(read?.steps)) return;
    await keepRead('tutorial', read);
    readAt = Date.now();
    const waiting = await waitingWrites();
    if (asked === turn) hold(overTutorial(read, waiting));
  } catch {
    // Read again the next time it may have moved.
  }
}

/** Whether the tutorial is skipped or done: only its own commands move it then. */
export function tutorialOver(): boolean {
  return held !== null && (held.skipped || held.completed);
}

/**
 * Reads the tutorial again once the api has had the time to note a step,
 * and once more should it be late: called when a command of the user went
 * through, now or at `since` (epoch ms). Nothing is asked once the tutorial
 * is skipped or done, which no command but its own changes, nor once it has
 * moved.
 */
export function followTutorial(since: number = Date.now()): void {
  stopFollowing();
  if (tutorialOver()) return;
  const before = said(held);
  const now = Date.now();
  const waits = SETTLE_MS.map((ms) => since + ms - now);
  // The api has had the time already: it is asked now, once.
  if (waits.some((ms) => !(ms > 0))) void refreshTutorial();
  timers = waits
    .filter((ms) => ms > 0)
    .map((ms) =>
      setTimeout(() => {
        if (said(held) === before) void refreshTutorial();
      }, ms)
    );
}

async function marks(): Promise<Partial<Record<Changed, string>>> {
  const [recipes, plats, list] = await Promise.all([
    lastChange('recipes'),
    lastChange('plats'),
    lastChange('list'),
  ]);
  return { recipes, plats, list };
}

/** Notes the marks the other screens have left: what comes after is new. */
export async function watchTutorial(): Promise<void> {
  seen = await marks();
}

/**
 * The container is back in front: the tutorial is read again, once. When a
 * screen pushed on top wrote what the step the user is at asks for, it is
 * read once the api has had the time to note it, as after a command. Once
 * skipped or done, it is only read when it was long ago.
 */
export async function tutorialShown(): Promise<void> {
  const before = seen;
  const now = await marks();
  seen = now;
  const step = held === null ? undefined : currentStep(held);
  const what = step === undefined ? undefined : MARKS[step];
  if (what !== undefined && now[what] !== before[what]) {
    followTutorial(Number(now[what]) || undefined);
    return;
  }
  if (tutorialOver() && Date.now() - readAt < STALE_MS) return;
  await refreshTutorial();
}

/**
 * Skips the tutorial, on every device: the steps done stay done. Here at
 * once, and at the api once it can be reached.
 */
export async function skip(): Promise<void> {
  await say({ kind: 'tutorial.skip' });
  turn++;
  if (held !== null) hold({ ...held, skipped: true });
}

/** Starts the tutorial over, on every device: as it is skipped. */
export async function restart(): Promise<void> {
  await say({ kind: 'tutorial.restart' });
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
  readAt = 0;
  seen = {};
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
