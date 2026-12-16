import { ApiError } from './api/client.js';
import {
  type Aisle,
  CHECKS_AT_ONCE,
  type Item,
  checkItem,
  checkItems,
  getGroceries,
  makeAisle,
} from './api/groceries.js';
import {
  GROCERIES_AISLES as AISLES,
  GROCERIES_ITEMS as ITEMS,
  GROCERIES_WAITING as WAITING,
  keep,
  kept,
} from './store.js';
import { overAisles, waitingWrites } from './waiting.js';
import { afterWrites } from './writes.js';

/**
 * The groceries as the device keeps them, in its local store, to be read in
 * the shop with or without a connection: the items as the api last said
 * them, and what the user checked since.
 *
 * An item is checked on the device first, and at once; the api is told
 * behind, now when it answers (`tellChecks`: the one request of a tap),
 * later when it does not: what waits is kept from one start of the app to
 * the next, and sent once the api is back, all of it at once
 * (`syncGroceries`). Each item waits with the last thing said of it only.
 *
 * The items are only written when the api said them. What it took of a tap
 * stays with what the user checked, marked as sent, until then: a tap
 * writes the few items checked since, never the whole of the groceries.
 *
 * The aisles the user sorts them into are kept with them, as the api last
 * said them, so the order of the store holds without a connection. What
 * the user says of them goes through the commands that can wait
 * (`lib/writes.ts`), and is shown over what is kept until the api is told.
 * An aisle is the one thing made here (`addAisle`), and only with the api:
 * it names it.
 *
 * It is its user's alone: forgotten with the rest of what the device keeps
 * of a kitchen when someone else signs in (`claimKitchen`).
 */

/** What the user said of an item since the api last said the groceries. */
interface Said {
  checked: boolean;
  /** How much the list called for when it was said (`calledFor`). */
  needed: string;
  /** When the api took it (epoch ms); left out while it waits to be told. */
  sent?: number;
}

/**
 * How long what the api took stands over what it answers: the node that
 * reads the groceries may be a moment behind the one that took the check.
 */
const SENT_STANDS_MS = 5000;

/** The groceries to show. */
export interface Kept {
  /** The items, each checked and in the aisle the user last said. */
  items: Item[];
  /** The aisles of the user, in the order they walk them. */
  aisles: Aisle[];
  /** How many items wait for the api to be told of them. */
  waiting: number;
}

/**
 * How much the list calls for of `item`, as one word: each of its amounts,
 * in its unit, nothing when no recipe says. What is said of an item is said
 * of that much, and of nothing once the list calls for more, less, or in
 * another unit: the api forgets it the same way. It rounds the amounts, so
 * the same reads the same.
 */
function calledFor(item: Item): string {
  return item.amounts
    .filter((amount) => amount.quantity !== undefined)
    .map((amount) => `${amount.id}=${amount.quantity}`)
    .join(' ');
}

async function waiting(): Promise<Record<string, Said>> {
  const said = await kept<Record<string, Partial<Said>>>(WAITING);
  const read: Record<string, Said> = {};
  if (!said || typeof said !== 'object') return read;
  Object.entries(said).forEach(([id, one]) => {
    if (typeof one?.checked !== 'boolean') return;
    read[id] = {
      checked: one.checked,
      // Kept before an item had several amounts, it is said of nothing,
      // but for an item no recipe says how much of.
      needed: typeof one.needed === 'string' ? one.needed : '',
      sent: typeof one.sent === 'number' ? one.sent : undefined,
    };
  });
  return read;
}

// What rewrites what waits does it after the one before: two that read it
// at the same time would each write it without what the other said.
let last: Promise<unknown> = Promise.resolve();

function inTurn<T>(write: () => Promise<T>): Promise<T> {
  const turn = last.then(write, write);
  last = turn.catch(() => {});
  return turn;
}

/** What of `said` the api was not told yet. */
function unsent(said: Record<string, Said>): [string, Said][] {
  return Object.entries(said).filter(([, one]) => one.sent === undefined);
}

/** Whether `one` is still what `now` says of the item. */
function still(now: Said | undefined, one: Said): boolean {
  return (
    now !== undefined &&
    now.checked === one.checked &&
    now.sent === one.sent &&
    now.needed === one.needed
  );
}

/** How many items wait for the api to be told of them. */
export async function waitingChecks(): Promise<number> {
  return unsent(await waiting()).length;
}

/** The aisles as the device keeps them. */
async function keptAisles(): Promise<Aisle[]> {
  const aisles = await kept<Aisle[]>(AISLES);
  return Array.isArray(aisles) ? aisles : [];
}

/** `items` and `aisles` with what the user said since over them. */
async function shown(items: Item[], aisles: Aisle[]): Promise<Kept> {
  const said = await waiting();
  const sorted = overAisles({ items, aisles }, await waitingWrites());
  return {
    items: sorted.items.map((item) => {
      const one = said[item.id];
      return one && calledFor(item) === one.needed ? { ...item, checked: one.checked } : item;
    }),
    aisles: sorted.aisles,
    waiting: unsent(said).length,
  };
}

/** The groceries as the device keeps them, `null` when it never read them. */
export async function keptGroceries(): Promise<Kept | null> {
  const items = await kept<Item[]>(ITEMS);
  if (!Array.isArray(items)) return null;
  // Kept before an item had several amounts, it is shown without any until
  // the api says the groceries again.
  const read = items.map((item) => (Array.isArray(item.amounts) ? item : { ...item, amounts: [] }));
  return shown(read, await keptAisles());
}

/**
 * Makes an aisle that goes by `name`, after those there are, and keeps it
 * with the others. Rejects when the api cannot be reached or refuses: an
 * aisle is not made without it.
 */
export async function addAisle(name: string): Promise<void> {
  const aisle = await makeAisle(name);
  const aisles = await keptAisles();
  if (!aisles.some((one) => one.id === aisle.id)) await keep(AISLES, [...aisles, aisle]);
}

/**
 * Keeps that the user put `item` in the basket (`checked`) or back among
 * what is to buy, in place of what waited of it, for the api to be told
 * (`syncGroceries`).
 */
export function check(item: Item, checked: boolean): Promise<void> {
  return inTurn(async () => {
    const said = await waiting();
    said[item.id] = { checked, needed: calledFor(item) };
    await keep(WAITING, said);
  });
}

/**
 * Rewrites what is kept of the items of `told`, each unless the user said
 * something else of it meanwhile: `after` answers what is kept of one in
 * its place, nothing to forget it. One write for them all.
 */
function settle(told: [string, Said][], after: (id: string, one: Said) => Said | undefined) {
  if (told.length === 0) return Promise.resolve();
  return inTurn(async () => {
    const said = await waiting();
    let changed = false;
    told.forEach(([id, one]) => {
      if (!still(said[id], one)) return;
      const then = after(id, one);
      if (then) said[id] = then;
      else delete said[id];
      changed = true;
    });
    if (changed) await keep(WAITING, said);
  });
}

/**
 * Tells the api what `said` says, together: the one item by its own route,
 * several in one request. Answers the items the api says the list calls
 * for no more.
 */
async function tell(said: [string, Said][]): Promise<string[]> {
  if (said.length === 1) {
    const [id, one] = said[0]!;
    try {
      await checkItem(id, one.checked);
    } catch (err) {
      // The list changed since the groceries were read.
      if (err instanceof ApiError && err.status === 404) return [id];
      throw err;
    }
    return [];
  }
  for (let from = 0; from < said.length; from += CHECKS_AT_ONCE) {
    const some = said.slice(from, from + CHECKS_AT_ONCE);
    await checkItems(some.map(([id, one]) => ({ id, checked: one.checked })));
  }
  return [];
}

// The api is told one thing at a time: what is read of the groceries is
// never from before a check that is on its way.
let line: Promise<unknown> = Promise.resolve();

function alone<T>(talk: () => Promise<T>): Promise<T> {
  const turn = line.then(talk, talk);
  line = turn.catch(() => {});
  return turn;
}

/** `run`, one at a time: asked while one runs, another follows it. */
function oneAtATime<T>(run: () => Promise<T>): () => Promise<T> {
  let running: Promise<T> | null = null;
  let next: Promise<T> | null = null;
  const start = (): Promise<T> => {
    if (running === null) {
      const started: Promise<T> = alone(run).finally(() => {
        if (running === started) running = null;
      });
      running = started;
      return started;
    }
    if (next === null) {
      const after = () => {
        next = null;
        return start();
      };
      next = running.then(after, after);
    }
    return next;
  };
  return start;
}

/**
 * Tells the api what waits, without reading the groceries: what a tap
 * costs. What it took stays kept as sent, for the groceries to be shown as
 * the user left them until the api says them again. Rejects when the api
 * cannot be reached or refuses: what was not told still waits.
 */
export const tellChecks: () => Promise<void> = oneAtATime(async () => {
  const told = unsent(await waiting());
  if (told.length === 0) return;
  const gone = await tell(told);
  const sent = Date.now();
  await settle(told, (id, one) => (gone.includes(id) ? undefined : { ...one, sent }));
});

/**
 * Reads the groceries from the api, tells it what waits, and answers them
 * as they then stand; they are kept in place of what the device held.
 * Rejects when the api cannot be reached or refuses: what was not told
 * still waits. One at a time: asked while one runs, another follows it.
 */
export const syncGroceries: () => Promise<Kept> = oneAtATime(async () => {
  // Once what the user said of their aisles is told: what is read is then
  // not from before it.
  const groceries = await afterWrites(getGroceries);
  const { items } = groceries;
  const aisles = Array.isArray(groceries.aisles) ? groceries.aisles : [];
  const read = Date.now();
  // What the api already says, and what is said of nothing any more.
  const settled: [string, Said][] = [];
  const told: [string, Said][] = [];
  Object.entries(await waiting()).forEach(([id, one]) => {
    const item = items.find((found) => found.id === id);
    // What was said of an item the list no longer calls for, or calls for
    // another amount of, is said of nothing: the api would have forgotten
    // it too.
    if (!item || calledFor(item) !== one.needed || item.checked === one.checked) {
      settled.push([id, one]);
    } else if (one.sent === undefined) {
      told.push([id, one]);
    } else if (read - one.sent > SENT_STANDS_MS) {
      // Said otherwise on another device since.
      settled.push([id, one]);
    }
  });
  try {
    const gone = await tell(told);
    told.forEach(([id, one]) => {
      const item = items.find((found) => found.id === id);
      if (item && !gone.includes(id)) item.checked = one.checked;
    });
    settled.push(...told);
  } finally {
    await settle(settled, () => undefined);
    await keep(ITEMS, items);
    await keep(AISLES, aisles);
  }
  return shown(items, aisles);
});

/**
 * Tells the api what waits, when something does. Says nothing of how it
 * went: what could not be told waits for the next time.
 */
export async function sendChecks(): Promise<void> {
  try {
    if ((await waitingChecks()) > 0) await syncGroceries();
  } catch {
    // Still waiting.
  }
}
