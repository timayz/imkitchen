import type { Recipe } from './api/recipes.js';
import { GROCERIES_ITEMS, GROCERIES_WAITING, keep, kept } from './store.js';
import { cancelTimerAlarm } from './timer-alarm.js';

/**
 * What cooking keeps on the device, in its local store, and nowhere else:
 * the recipes the app has read, for one to be cooked without a connection,
 * and for each recipe being cooked the step the user is on and the timers
 * they started; and for each recipe they read, where they were on its page.
 * The api is told nothing of it, and another device knows
 * nothing of it.
 *
 * A cooking is kept from the moment its screen opens until it is finished
 * or stopped: it outlives the screen, the app and the session.
 */

/** Where the user is in a recipe they are cooking. */
export interface Cooking {
  /** The step they are on, from 0. */
  step: number;
  /** The timers they started: when each rings (epoch ms), by its step. */
  timers: Record<string, number>;
  /** What the recipe was when it was last shown, for the app to say it. */
  title: string;
  steps: number;
}

/** How many recipes are kept, the last read first; one being cooked stays. */
const KEPT = 30;

const KEPT_IDS = 'recipes.kept';
const COOKED_IDS = 'cooking.ids';
const OWNER = 'kitchen.owner';

function recipeKey(id: string): string {
  return `recipe.${id}`;
}

function cookingKey(id: string): string {
  return `cooking.${id}`;
}

function readingKey(id: string): string {
  return `reading.${id}`;
}

/** The ring of the timer of a step: one per recipe and step. */
export function timerId(recipeId: string, step: number | string): string {
  return `cooking:${recipeId}:${step}`;
}

async function ids(key: string): Promise<string[]> {
  const list = await kept<unknown>(key);
  return Array.isArray(list) ? list.filter((id): id is string => typeof id === 'string') : [];
}

// What rewrites a list of ids waits for the one before: two that read it at
// the same time would each write it without what the other added.
let last: Promise<unknown> = Promise.resolve();

function inTurn<T>(write: () => Promise<T>): Promise<T> {
  const turn = last.then(write, write);
  last = turn.catch(() => {});
  return turn;
}

/** Keeps `recipe` as it was just read, in place of what was kept of it. */
export function keepRecipe(recipe: Recipe): Promise<void> {
  return inTurn(async () => {
    await keep(recipeKey(recipe.id), recipe);
    const [read, cooked] = await Promise.all([ids(KEPT_IDS), ids(COOKED_IDS)]);
    const stay: string[] = [];
    const drop: string[] = [];
    [recipe.id, ...read.filter((id) => id !== recipe.id)].forEach((id) => {
      (stay.length < KEPT || cooked.includes(id) ? stay : drop).push(id);
    });
    await Promise.all(
      drop.flatMap((id) => [keep(recipeKey(id), null), keep(readingKey(id), null)])
    );
    await keep(KEPT_IDS, stay);
  });
}

/** The recipe as the app last read it, `null` when it never did. */
export function keptRecipe(id: string): Promise<Recipe | null> {
  return kept<Recipe>(recipeKey(id));
}

/** The recipes the app has read, the last read first. */
export async function keptRecipes(): Promise<Recipe[]> {
  const read = await Promise.all((await ids(KEPT_IDS)).map(keptRecipe));
  return read.filter((recipe): recipe is Recipe => recipe !== null);
}

/** Where the user left the recipe, `null` when they are not cooking it. */
export async function cookingOf(id: string): Promise<Cooking | null> {
  const left = await kept<Partial<Cooking>>(cookingKey(id));
  if (!left || typeof left.step !== 'number') return null;
  return {
    step: left.step,
    timers: left.timers && typeof left.timers === 'object' ? left.timers : {},
    title: typeof left.title === 'string' ? left.title : '',
    steps: typeof left.steps === 'number' ? left.steps : 0,
  };
}

/** Keeps where the user is in the recipe. */
export function saveCooking(id: string, cooking: Cooking): Promise<void> {
  return inTurn(async () => {
    await keep(cookingKey(id), cooking);
    const cooked = await ids(COOKED_IDS);
    if (!cooked.includes(id)) await keep(COOKED_IDS, [...cooked, id]);
  });
}

async function end(id: string): Promise<void> {
  const left = await cookingOf(id);
  Object.keys(left?.timers ?? {}).forEach((step) => cancelTimerAlarm(timerId(id, step)));
  await keep(cookingKey(id), null);
  const cooked = await ids(COOKED_IDS);
  if (cooked.includes(id)) {
    await keep(
      COOKED_IDS,
      cooked.filter((one) => one !== id)
    );
  }
}

/**
 * The cooking of the recipe is over, finished or stopped: nothing is kept
 * of it, and none of its timers rings.
 */
export function endCooking(id: string): Promise<void> {
  return inTurn(() => end(id));
}

/**
 * Where the user is in a recipe they are reading: the step they marked, and
 * how far down its page they were. Kept so that the page opens there again
 * after the phone was locked, the app left, or closed by the system.
 */
export interface Reading {
  /** The step they marked as the one they are at, from 0. */
  step?: number;
  /** How far the page was scrolled, in pixels. */
  offset: number;
}

/** Where the user left the page of the recipe, `null` when it was never read. */
export async function readingOf(id: string): Promise<Reading | null> {
  const left = await kept<Partial<Reading>>(readingKey(id));
  if (!left || typeof left.offset !== 'number') return null;
  return {
    offset: Math.max(left.offset, 0),
    step: typeof left.step === 'number' ? left.step : undefined,
  };
}

/** Keeps where the user is on the page of the recipe. */
export function keepReading(id: string, reading: Reading): Promise<void> {
  return keep(readingKey(id), reading);
}

/** The recipes being cooked, in the order they were started. */
export async function beingCooked(): Promise<{ id: string; cooking: Cooking }[]> {
  const cooked = await ids(COOKED_IDS);
  const left = await Promise.all(cooked.map(cookingOf));
  const found: { id: string; cooking: Cooking }[] = [];
  left.forEach((cooking, index) => {
    if (cooking) found.push({ id: cooked[index]!, cooking });
  });
  return found;
}

async function forget(id: string): Promise<void> {
  await end(id);
  await keep(recipeKey(id), null);
  await keep(readingKey(id), null);
  const read = await ids(KEPT_IDS);
  if (read.includes(id)) {
    await keep(
      KEPT_IDS,
      read.filter((one) => one !== id)
    );
  }
}

/** The recipe no longer exists: nothing is kept of it, nor of its cooking. */
export function forgetRecipe(id: string): Promise<void> {
  return inTurn(() => forget(id));
}

/**
 * Whoever signs in finds what they kept, and nothing of someone else: what
 * the device keeps is forgotten when its user is no longer `userId`. A
 * session that ended leaves it all, for the same user to come back to.
 */
export function claimKitchen(userId: string): Promise<void> {
  return inTurn(async () => {
    if ((await kept<unknown>(OWNER)) === userId) return;
    const [read, cooked] = await Promise.all([ids(KEPT_IDS), ids(COOKED_IDS)]);
    // One after the other: each rewrites the lists of ids.
    await [...new Set([...read, ...cooked])].reduce(
      (done, id) => done.then(() => forget(id)),
      Promise.resolve()
    );
    // Their groceries too, and what they checked that the api was not told.
    await keep(GROCERIES_ITEMS, null);
    await keep(GROCERIES_WAITING, null);
    await keep(OWNER, userId);
  });
}
