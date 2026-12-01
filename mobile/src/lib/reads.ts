import { READS, keep, kept, readKey } from './store.js';

/**
 * What the api last said, kept on the device by resource: a screen shows
 * what is kept at once, then what the api answers, and what is kept alone
 * when it cannot be reached. A recipe is kept with what cooks it
 * (`lib/cooking.ts`), the groceries with their checks (`lib/groceries.ts`).
 *
 * It is its user's alone: forgotten with the rest of what the device keeps
 * of a kitchen when someone else signs in (`claimKitchen`).
 */

/** What there is one of per user, each kept under its own name. */
const ONES = ['recipes', 'plats', 'list', 'settings', 'devices', 'tutorial'] as const;

/**
 * A resource: one of those a user has one of (the first page of their
 * recipes, of their dishes, …), or one of many, named with its id.
 */
export type Resource = (typeof ONES)[number] | `plat.${string}`;

/** How many of those named with an id are kept: the ones read last. */
const KEPT = 40;

function isOne(resource: string): boolean {
  return (ONES as readonly string[]).includes(resource);
}

async function many(): Promise<string[]> {
  const list = await kept<unknown>(READS);
  return Array.isArray(list) ? list.filter((one): one is string => typeof one === 'string') : [];
}

// What rewrites the list of what is kept does it after the one before.
let last: Promise<unknown> = Promise.resolve();

function inTurn<T>(write: () => Promise<T>): Promise<T> {
  const turn = last.then(write, write);
  last = turn.catch(() => {});
  return turn;
}

/** Keeps `value` as what the api last said of `resource`; `null` forgets it. */
export function keepRead(resource: Resource, value: unknown): Promise<void> {
  // The tabs keep what there is one of, the screens pushed on top the rest:
  // the list of those is only ever rewritten by the screen in front.
  if (isOne(resource)) return keep(readKey(resource), value);
  return inTurn(async () => {
    await keep(readKey(resource), value);
    const others = (await many()).filter((one) => one !== resource);
    const stay = value === null ? others : [resource, ...others];
    await Promise.all(stay.slice(KEPT).map((one) => keep(readKey(one), null)));
    await keep(READS, stay.slice(0, KEPT));
  });
}

/** What the api last said of `resource`, `null` when it was never read. */
export function keptRead<T>(resource: Resource): Promise<T | null> {
  return kept<T>(readKey(resource));
}

/** Forgets everything that was read. */
export function forgetReads(): Promise<void> {
  return inTurn(async () => {
    await Promise.all([...ONES, ...(await many())].map((one) => keep(readKey(one), null)));
    await keep(READS, null);
  });
}

/**
 * Empties what is kept of `resource`, and leaves the list of what is kept
 * as it is: for who is not the screen that read it.
 */
export function dropRead(resource: Resource): Promise<void> {
  return keep(readKey(resource), null);
}
