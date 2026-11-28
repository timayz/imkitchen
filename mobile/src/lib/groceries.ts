import { ApiError } from './api/client.js';
import { type Item, checkItem, getGroceries } from './api/groceries.js';
import { GROCERIES_ITEMS as ITEMS, GROCERIES_WAITING as WAITING, keep, kept } from './store.js';

/**
 * The groceries as the device keeps them, in its local store, to be read in
 * the shop with or without a connection: the items as the api last said
 * them, and what the user checked since that the api has not taken yet.
 *
 * An item is checked on the device first, and at once; the api is told
 * behind (`syncGroceries`), now when it answers, later when it does not:
 * what waits is kept from one start of the app to the next, and sent once
 * the api is back. Each item waits with the last thing said of it only.
 *
 * It is its user's alone: forgotten with the rest of what the device keeps
 * of a kitchen when someone else signs in (`claimKitchen`).
 */

/** What the user said of an item, that the api has not taken yet. */
interface Said {
  checked: boolean;
  /** How much the list called for when it was said. */
  needed?: number;
}

/** The groceries to show. */
export interface Kept {
  /** The items, each checked as the user last said. */
  items: Item[];
  /** How many items wait for the api to be told of them. */
  waiting: number;
}

/** Half of what the api rounds an amount to: closer than that is the same. */
const GRAIN = 0.0005;

/** Whether the list calls for as much as when something was said. */
function sameAmount(one: number | undefined, other: number | undefined): boolean {
  if (one === undefined || other === undefined) return one === other;
  return Math.abs(one - other) < GRAIN;
}

async function waiting(): Promise<Record<string, Said>> {
  const said = await kept<Record<string, Partial<Said>>>(WAITING);
  const read: Record<string, Said> = {};
  if (!said || typeof said !== 'object') return read;
  Object.entries(said).forEach(([id, one]) => {
    if (typeof one?.checked !== 'boolean') return;
    read[id] = {
      checked: one.checked,
      needed: typeof one.needed === 'number' ? one.needed : undefined,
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

/** `items` with what waits said over them. */
async function shown(items: Item[]): Promise<Kept> {
  const said = await waiting();
  return {
    items: items.map((item) => {
      const one = said[item.id];
      return one && sameAmount(item.quantity, one.needed)
        ? { ...item, checked: one.checked }
        : item;
    }),
    waiting: Object.keys(said).length,
  };
}

/** The groceries as the device keeps them, `null` when it never read them. */
export async function keptGroceries(): Promise<Kept | null> {
  const items = await kept<Item[]>(ITEMS);
  return Array.isArray(items) ? shown(items) : null;
}

/**
 * Keeps that the user put `item` in the basket (`checked`) or back among
 * what is to buy, in place of what waited of it, for the api to be told
 * (`syncGroceries`).
 */
export function check(item: Item, checked: boolean): Promise<void> {
  return inTurn(async () => {
    const said = await waiting();
    said[item.id] = { checked, needed: item.quantity };
    await keep(WAITING, said);
  });
}

/** The api was told what `one` says of the item, or has no use for it. */
function taken(id: string, one: Said): Promise<void> {
  return inTurn(async () => {
    const said = await waiting();
    const now = said[id];
    // Unless the user said something else of it meanwhile.
    if (!now || now.checked !== one.checked || !sameAmount(now.needed, one.needed)) return;
    delete said[id];
    await keep(WAITING, said);
  });
}

async function run(): Promise<Kept> {
  const { items } = await getGroceries();
  const said = await waiting();
  const ids = Object.keys(said);
  try {
    for (let index = 0; index < ids.length; index++) {
      const id = ids[index]!;
      const one = said[id]!;
      const item = items.find((found) => found.id === id);
      // What was said of an item the list no longer calls for, or calls
      // for another amount of, is said of nothing: the api would have
      // forgotten it too.
      if (item && sameAmount(item.quantity, one.needed) && item.checked !== one.checked) {
        try {
          await checkItem(id, one.checked);
          item.checked = one.checked;
        } catch (err) {
          // The list changed since it was read a moment ago.
          if (!(err instanceof ApiError && err.status === 404)) throw err;
        }
      }
      await taken(id, one);
    }
  } finally {
    await keep(ITEMS, items);
  }
  return shown(items);
}

let running: Promise<Kept> | null = null;
let next: Promise<Kept> | null = null;

/**
 * Reads the groceries from the api, tells it what waits, and answers them
 * as they then stand; they are kept in place of what the device held.
 * Rejects when the api cannot be reached or refuses: what was not told
 * still waits. One at a time: asked while one runs, another follows it.
 */
export function syncGroceries(): Promise<Kept> {
  if (running === null) {
    const started: Promise<Kept> = run().finally(() => {
      if (running === started) running = null;
    });
    running = started;
    return started;
  }
  if (next === null) {
    const after = () => {
      next = null;
      return syncGroceries();
    };
    next = running.then(after, after);
  }
  return next;
}

/**
 * Tells the api what waits, when something does. Says nothing of how it
 * went: what could not be told waits for the next time.
 */
export async function sendChecks(): Promise<void> {
  try {
    if (Object.keys(await waiting()).length > 0) await syncGroceries();
  } catch {
    // Still waiting.
  }
}
