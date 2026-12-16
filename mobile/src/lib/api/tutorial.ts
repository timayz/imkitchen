import { command, read } from './client.js';

/**
 * The tutorial of the user (`/v1/tutorial/*`): the five steps a new user is
 * walked through, and how far they are. It is the api's, one per user, so
 * it is the same on every device they sign in on, the web application
 * included.
 *
 * No command does a step for its own sake: each is done by what it names (a
 * recipe written, a dish composed, …), wherever it is made from, and the api
 * notes it a moment later.
 */

/** The steps, in the order the tutorial goes through them. */
export const STEPS = ['recipe', 'plat', 'settings', 'list', 'groceries'] as const;

export type Step = (typeof STEPS)[number];

export interface StepProgress {
  step: Step;
  /** The user did it. */
  completed: boolean;
}

export interface Tutorial {
  /** Every step, in the order the tutorial goes through them. */
  steps: StepProgress[];
  /** The user does not want to be walked through. */
  skipped: boolean;
  /** Every step is done. */
  completed: boolean;
}

export function getTutorial(): Promise<Tutorial> {
  return read<Tutorial>(['tutorial']);
}

/** Skips the tutorial, on every device: the steps done stay done. */
export function skipTutorial(): Promise<void> {
  return command('POST', ['tutorial', 'skip']);
}

/** Starts the tutorial over, on every device: no step is done, nor is it skipped. */
export function restartTutorial(): Promise<void> {
  return command('POST', ['tutorial', 'restart']);
}
