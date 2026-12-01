import { ApiError } from './api/client.js';
import { CHECKS_AT_ONCE, type Item, checkItem, checkItems, getGroceries } from './api/groceries.js';
import { GROCERIES_ITEMS as ITEMS, GROCERIES_WAITING as WAITING, keep, kept } from './store.js';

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
 * It is its user's alone: forgotten with the rest of what the device keeps
 * of a kitchen when someone else signs in (`claimKitchen`).
 */

/** What the user said of an item since the api last said the groceries. */
interface Said {
  checked: boolean;
  /** How much the list called for when it was said. */
  needed?: number;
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
    sameAmount(now.needed, one.needed)
  );
}

/** How many items wait for the api to be told of them. */
export async function waitingChecks(): Promise<number> {
  return unsent(await waiting()).length;
}

/** `items` with what the user said since over them. */
async function shown(items: Item[]): Promise<Kept> {
  const said = await waiting();
  return {
    items: items.map((item) => {
      const one = said[item.id];
      return one && sameAmount(item.quantity, one.needed)
        ? { ...item, checked: one.checked }
        : item;
    }),
    waiting: unsent(said).length,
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
  const { items } = await getGroceries();
  const read = Date.now();
  // What the api already says, and what is said of nothing any more.
  const settled: [string, Said][] = [];
  const told: [string, Said][] = [];
  Object.entries(await waiting()).forEach(([id, one]) => {
    const item = items.find((found) => found.id === id);
    // What was said of an item the list no longer calls for, or calls for
    // another amount of, is said of nothing: the api would have forgotten
    // it too.
    if (!item || !sameAmount(item.quantity, one.needed) || item.checked === one.checked) {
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
  }
  return shown(items);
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
