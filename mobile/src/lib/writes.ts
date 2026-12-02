import { ApiError, NetworkError } from './api/client.js';
import {
  type Aisle,
  type Item,
  orderAisles,
  placeItem,
  removeAisle,
  renameAisle,
} from './api/groceries.js';
import { type Entry, type List, addEntry, removeEntry, replaceEntry } from './api/list.js';
import { type PlatPage, deletePlat } from './api/plats.js';
import { type Settings, getSettings, setLanguage, setList } from './api/settings.js';
import { type Tutorial, restartTutorial, skipTutorial } from './api/tutorial.js';
import { type Changed, noteChange } from './changes.js';
import { type Resource, dropRead, keepRead, keptRead } from './reads.js';
import { GROCERIES_AISLES, GROCERIES_ITEMS, keep, kept } from './store.js';
import {
  type Waiting,
  type Write,
  overAisles,
  overList,
  overPlats,
  overSettings,
  overTutorial,
  refuse,
  taken,
  wait,
  waitingWrites,
} from './waiting.js';

/**
 * The commands that can wait for the api: a meal put on the list, taken off
 * it or replaced, a dish deleted, the settings, the tutorial skipped or
 * started over, an aisle of the groceries renamed or removed, the aisles
 * put in order, an item put in one. Each says a whole thing, which holds
 * whenever it is heard.
 *
 * One is sent at once when the api answers (`say`). When it does not, it
 * waits on the device (`lib/waiting.ts`), is shown as if it were done, and
 * is sent with the others, in the order they were made, once the api
 * answers again (`sendWrites`, which the shell of `main` calls). One the
 * api then refuses is dropped, and the user told what it said.
 *
 * Everything else cannot wait: it takes the api to make an aisle, which it
 * names with an id of its own, to make a recipe of a page,
 * to work on a picture, to check a password, to draw a list, and a form
 * that is written offline would be refused long after it was left.
 */

/** Tells the api of `write`, and answers what it said. */
async function tell(write: Write): Promise<unknown> {
  switch (write.kind) {
    case 'list.add':
      return addEntry(write.body);
    case 'list.remove':
      return removeEntry(write.entry);
    case 'list.replace':
      return replaceEntry(write.entry, write.body);
    case 'plat.delete':
      return deletePlat(write.id);
    case 'settings.list':
      return setList(write.body);
    case 'settings.language':
      return setLanguage(write.language);
    case 'tutorial.skip':
      return skipTutorial();
    case 'tutorial.restart':
      return restartTutorial();
    case 'aisle.rename':
      return renameAisle(write.id, write.name);
    case 'aisle.remove':
      return removeAisle(write.id);
    case 'aisles.order':
      return orderAisles(write.ids);
    case 'item.place':
      return placeItem(write.item, write.aisle);
  }
}

/**
 * Says `write` over the groceries the device keeps, when it keeps them:
 * they are shown as the user left them until the api says them again.
 */
async function rewriteGroceries(write: Write): Promise<void> {
  const items = await kept<Item[]>(GROCERIES_ITEMS);
  if (!Array.isArray(items)) return;
  const aisles = await kept<Aisle[]>(GROCERIES_AISLES);
  const after = overAisles({ items, aisles: Array.isArray(aisles) ? aisles : [] }, [
    { id: '', write },
  ]);
  await keep(GROCERIES_ITEMS, after.items);
  await keep(GROCERIES_AISLES, after.aisles);
}

/** Says `write` over what is kept of `resource`, when something is. */
async function rewrite<T>(resource: Resource, over: (read: T) => T): Promise<void> {
  const read = await keptRead<T>(resource);
  if (read !== null) await keepRead(resource, over(read));
}

/** What a list is once `write` is done, as the api holds it. */
function listAfter(list: List, write: Write): List {
  const waiting: Waiting[] = [{ id: '', write }];
  return { entries: overList(list, waiting).map(({ waiting: _, ...entry }) => entry) };
}

/**
 * The api took `write`, and answered `said`: what the device keeps of what
 * it changes says so too, and the other bundles are told to read again.
 */
async function done(write: Write, said: unknown): Promise<void> {
  let mark: Changed | undefined;
  switch (write.kind) {
    case 'list.add': {
      const entry = said as Entry | undefined;
      if (entry?.id) {
        await rewrite<List>('list', (list) => ({ entries: [...list.entries, entry] }));
      }
      mark = 'list';
      break;
    }
    case 'list.remove':
    case 'list.replace':
      await rewrite<List>('list', (list) => listAfter(list, write));
      mark = 'list';
      break;
    case 'plat.delete':
      await rewrite<PlatPage>('plats', (page) => ({
        ...page,
        plats: overPlats(page.plats, [{ id: '', write }]),
      }));
      await rewrite<List>('list', (list) => listAfter(list, write));
      await dropRead(`plat.${write.id}`);
      mark = 'plats';
      break;
    case 'settings.list':
    case 'settings.language':
      await rewrite<Settings>('settings', (settings) =>
        overSettings(settings, [{ id: '', write }])
      );
      break;
    case 'tutorial.skip':
    case 'tutorial.restart':
      await rewrite<Tutorial>('tutorial', (tutorial) =>
        overTutorial(tutorial, [{ id: '', write }])
      );
      break;
    case 'aisle.rename':
    case 'aisle.remove':
    case 'aisles.order':
    case 'item.place':
      await rewriteGroceries(write);
      break;
  }
  if (mark) await noteChange(mark);
}

/** What the api no longer holds needs no telling that it is gone. */
function gone(write: Write, err: ApiError): boolean {
  return err.status === 404 && (write.kind === 'list.remove' || write.kind === 'plat.delete');
}

/**
 * What there is nothing left to say of: an aisle removed on another device,
 * an item the list calls for no more. Nobody needs telling.
 */
function moot(write: Write, err: ApiError): boolean {
  return err.status === 404 && (write.kind === 'aisle.rename' || write.kind === 'item.place');
}

/**
 * Whether `write` waits after `err`. A meal is only put on the list later
 * when the api was not reached at all: one it may have taken would be there
 * twice.
 */
function waits(write: Write, err: unknown): boolean {
  if (!(err instanceof NetworkError)) return false;
  return write.kind !== 'list.add' || err.unreached;
}

// Whether this bundle is the one that sends what waits: the shell of `main`.
let sending = false;

/**
 * Makes the command `write`: `sent` when the api took it, `waiting` when it
 * could not be reached and the command is kept to be sent later. Rejects
 * when the api refuses it. After commands that wait, it waits its turn.
 */
export async function say(write: Write): Promise<'sent' | 'waiting'> {
  if ((await waitingWrites()).length === 0) {
    try {
      await done(write, await tell(write));
      return 'sent';
    } catch (err) {
      if (!waits(write, err)) throw err;
    }
  }
  await wait(write);
  // What `done` would have told them: there is something new to show.
  if (write.kind.startsWith('list.')) await noteChange('list');
  if (write.kind === 'plat.delete') await noteChange('plats');
  if (sending) void sendWrites();
  return 'waiting';
}

async function run(): Promise<void> {
  const waiting = await waitingWrites();
  for (let index = 0; index < waiting.length; index++) {
    const one = waiting[index]!;
    try {
      await done(one.write, await tell(one.write));
    } catch (err) {
      // The api cannot be reached: this one and those after it still wait.
      if (!(err instanceof ApiError)) return;
      // Signed out: they wait for the same user to sign in again.
      if (err.status === 401) return;
      if (gone(one.write, err)) await done(one.write, undefined);
      else if (!moot(one.write, err)) await refuse(one, err.message);
    }
    await taken(one.id);
  }
}

let running: Promise<void> | null = null;

/**
 * Tells the api what waits, in the order it was made, until it is all told
 * or the api no longer answers. Says nothing of how it went: what could not
 * be told waits for the next time. One at a time.
 */
export function sendWrites(): Promise<void> {
  if (running === null) {
    const started: Promise<void> = run()
      .catch(() => {})
      .finally(() => {
        if (running === started) running = null;
      });
    running = started;
  }
  return running;
}

/**
 * This bundle sends what waits from now on, until what is answered is
 * called: a command made after others that wait is sent with them at once.
 */
export function startSending(): () => void {
  sending = true;
  void sendWrites();
  return () => {
    sending = false;
  };
}

/**
 * What `ask` reads of the api once it was told what waits: what it answers
 * is then what the user last did. For the bundle that sends.
 */
export async function afterWrites<T>(ask: () => Promise<T>): Promise<T> {
  if (sending) await sendWrites();
  return ask();
}

/**
 * The settings of the user, with what waits said over them: as the api
 * says them, kept for the next time, or as they were kept when it cannot
 * be reached. Rejects when they were never read.
 */
export async function readSettings(): Promise<Settings> {
  let settings: Settings | null;
  try {
    settings = await getSettings();
    await keepRead('settings', settings);
  } catch (err) {
    settings = err instanceof NetworkError ? await keptRead<Settings>('settings') : null;
    if (settings === null) throw err;
  }
  return overSettings(settings, await waitingWrites());
}

/** The settings as the device keeps them, `null` when they were never read. */
export async function keptSettings(): Promise<Settings | null> {
  const settings = await keptRead<Settings>('settings');
  return settings && overSettings(settings, await waitingWrites());
}
