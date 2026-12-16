import { useEffect, useState } from '@lynx-js/react';

import type { Aisle, Item } from './api/groceries.js';
import type { Entry, EntryBody, List } from './api/list.js';
import type { Plat } from './api/plats.js';
import type { RecipeSummary } from './api/recipes.js';
import type { ListBody, Settings } from './api/settings.js';
import type { Tutorial } from './api/tutorial.js';
import type { Locale } from './i18n/index.js';
import { useShown } from './lifecycle.js';
import { WRITES, WRITES_REFUSED, keep, kept, writeKey } from './store.js';

/**
 * The commands that wait for the api to answer, kept on the device in the
 * order they were made: what the user did without a connection that can be
 * said later (`lib/writes.ts` says which, and sends them). Until then, what
 * the api last said is shown with what waits said over it (`overList`, …).
 *
 * Every bundle is its own JS runtime, and they share the store: each
 * command waits under a key of its own, which only its sender empties, and
 * the list of them is rewritten only when a command is added, by the screen
 * in front. Nothing here asks the api.
 */

/** A command that can wait, with what shows it meanwhile. */
export type Write =
  /** A meal put on the list: `recipe` or `plat` is what it shows. */
  | { kind: 'list.add'; body: EntryBody; recipe?: RecipeSummary; plat?: Plat }
  | { kind: 'list.remove'; entry: string }
  | { kind: 'list.replace'; entry: string; body: EntryBody; recipe?: RecipeSummary; plat?: Plat }
  | { kind: 'plat.delete'; id: string }
  | { kind: 'settings.list'; body: ListBody }
  | { kind: 'settings.language'; language: Locale | null }
  | { kind: 'tutorial.skip' }
  | { kind: 'tutorial.restart' }
  | { kind: 'aisle.rename'; id: string; name: string }
  | { kind: 'aisle.remove'; id: string }
  /** The aisles in the order the user walks them. */
  | { kind: 'aisles.order'; ids: string[] }
  /** An item put in an aisle, `null` for none: `name` is what it is sorted as. */
  | { kind: 'item.place'; item: string; name: string; aisle: string | null };

export interface Waiting {
  id: string;
  write: Write;
}

/** A command the api refused once it was sent: it was dropped. */
export interface Refused {
  id: string;
  kind: Write['kind'];
  /** What the api said of it, in the language it was asked in. */
  message: string;
}

/** What tells a meal that waits to be put on the list from one the api holds. */
const LOCAL = 'waiting-';

/** The id of the entry a meal shows as until the api gave it one. */
function localEntry(id: string): string {
  return `${LOCAL}${id}`;
}

/** Whether the entry is a meal the api was not told of yet. */
export function isLocalEntry(entry: string): boolean {
  return entry.startsWith(LOCAL);
}

const listeners = new Set<() => void>();

/** Calls `listener` each time this bundle changed what waits. */
export function onWaitingChange(listener: () => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

function changed(): void {
  listeners.forEach((listener) => listener());
}

async function ids(): Promise<string[]> {
  const list = await kept<unknown>(WRITES);
  return Array.isArray(list) ? list.filter((id): id is string => typeof id === 'string') : [];
}

// What changes what waits does it after the one before.
let last: Promise<unknown> = Promise.resolve();

function inTurn<T>(write: () => Promise<T>): Promise<T> {
  const turn = last.then(write, write);
  last = turn.catch(() => {});
  return turn;
}

/** The commands that wait, in the order they were made. */
export async function waitingWrites(): Promise<Waiting[]> {
  const listed = await ids();
  const writes = await Promise.all(listed.map((id) => kept<Write>(writeKey(id))));
  const waiting: Waiting[] = [];
  writes.forEach((write, index) => {
    if (write && typeof write.kind === 'string') waiting.push({ id: listed[index]!, write });
  });
  return waiting;
}

/** Whether `write` takes the place of `other`, which waited before it. */
function replaces(write: Write, other: Write): boolean {
  switch (write.kind) {
    case 'settings.list':
    case 'settings.language':
      return other.kind === write.kind;
    case 'tutorial.skip':
    case 'tutorial.restart':
      return other.kind === 'tutorial.skip' || other.kind === 'tutorial.restart';
    case 'list.remove':
      // Nothing is left to replace.
      return other.kind === 'list.replace' && other.entry === write.entry;
    case 'aisles.order':
      return other.kind === 'aisles.order';
    case 'aisle.rename':
      return other.kind === 'aisle.rename' && other.id === write.id;
    case 'item.place':
      return other.kind === 'item.place' && placedAs(other.name) === placedAs(write.name);
    default:
      return false;
  }
}

let made = 0;

/**
 * Keeps `write` after those that wait. One that says again what another
 * said takes its place, and a meal that waited to be put on the list is
 * only forgotten when it is taken off: the api has nothing to hear of it.
 */
export function wait(write: Write): Promise<void> {
  return inTurn(async () => {
    const waiting = await waitingWrites();
    const removed = write.kind === 'list.remove' ? write.entry : '';
    const local = isLocalEntry(removed);
    const drop = waiting.filter((one) =>
      local ? localEntry(one.id) === removed : replaces(write, one.write)
    );
    await Promise.all(drop.map((one) => keep(writeKey(one.id), null)));
    const stay = waiting.filter((one) => !drop.includes(one)).map((one) => one.id);
    if (!local) {
      const id = `${Date.now().toString(36)}${(made++).toString(36)}`;
      await keep(writeKey(id), write);
      stay.push(id);
    }
    await keep(WRITES, stay);
    changed();
  });
}

/** The api was told of the command `id`, or has no use for it. */
export async function taken(id: string): Promise<void> {
  await keep(writeKey(id), null);
  changed();
}

async function refusals(): Promise<Refused[]> {
  const list = await kept<Refused[]>(WRITES_REFUSED);
  return Array.isArray(list) ? list.filter((one) => typeof one?.message === 'string') : [];
}

/** The commands the api refused, for the user to be told. */
export function refusedWrites(): Promise<Refused[]> {
  return refusals();
}

/** Keeps that the api refused `one`, with what it said. */
export function refuse(one: Waiting, message: string): Promise<void> {
  return inTurn(async () => {
    const refused = await refusals();
    await keep(WRITES_REFUSED, [...refused, { id: one.id, kind: one.write.kind, message }]);
  });
}

/** The user was told of the refusal `id`. */
export function dismissRefusal(id: string): Promise<void> {
  return inTurn(async () => {
    const refused = (await refusals()).filter((one) => one.id !== id);
    await keep(WRITES_REFUSED, refused.length > 0 ? refused : null);
    changed();
  });
}

/** Forgets everything that waits, and what was refused. */
export function forgetWaiting(): Promise<void> {
  return inTurn(async () => {
    await Promise.all((await ids()).map((id) => keep(writeKey(id), null)));
    await keep(WRITES, null);
    await keep(WRITES_REFUSED, null);
    changed();
  });
}

/** A meal of the list, as it is shown: `waiting` until the api was told. */
export type Shown = Entry & { waiting?: boolean };

/** For how many a meal that waits is cooked, when a number was typed. */
function typed(body: EntryBody, otherwise: number): number {
  return typeof body.servings === 'number' ? body.servings : otherwise;
}

/**
 * The meals of `list` with what waits said over them. A meal put on it for
 * nobody in particular is cooked for `servings`, as the settings say.
 */
export function overList(list: List, waiting: Waiting[], servings = 0): Shown[] {
  let entries: Shown[] = list.entries;
  waiting.forEach(({ id, write }) => {
    switch (write.kind) {
      case 'list.add':
        // Unless nothing was kept to show it with.
        if (!write.recipe && !write.plat) return;
        entries = [
          ...entries,
          {
            id: localEntry(id),
            servings: typed(write.body, servings),
            recipe: write.recipe,
            plat: write.plat,
            waiting: true,
          },
        ];
        return;
      case 'list.remove':
        entries = entries.filter((entry) => entry.id !== write.entry);
        return;
      case 'list.replace':
        entries = entries.map((entry) => {
          if (entry.id !== write.entry) return entry;
          const meal =
            write.recipe || write.plat
              ? { recipe: write.recipe, plat: write.plat }
              : { recipe: entry.recipe, plat: entry.plat };
          return { id: entry.id, servings: typed(write.body, servings), ...meal, waiting: true };
        });
        return;
      case 'plat.delete':
        // A dish that is deleted leaves the list.
        entries = entries.filter((entry) => entry.plat?.id !== write.id);
        return;
    }
  });
  return entries;
}

/** `plats` without the dishes that wait to be deleted. */
export function overPlats(plats: Plat[], waiting: Waiting[]): Plat[] {
  const deleted = waiting.map(({ write }) => (write.kind === 'plat.delete' ? write.id : ''));
  return plats.filter((plat) => !deleted.includes(plat.id));
}

/** `settings` with what waits said over them. */
export function overSettings(settings: Settings, waiting: Waiting[]): Settings {
  let shown = settings;
  waiting.forEach(({ write }) => {
    if (write.kind === 'settings.language') {
      shown = { ...shown, language: write.language ?? undefined };
    } else if (write.kind === 'settings.list') {
      const { servings, meals } = write.body;
      shown = {
        ...shown,
        list: {
          // What is not a number is the api's to refuse.
          servings: typeof servings === 'number' ? servings : shown.list.servings,
          meals: typeof meals === 'number' ? meals : shown.list.meals,
        },
      };
    }
  });
  return shown;
}

/**
 * What a name goes by where it is sorted, when the api did not say: whatever
 * its case and its spacing.
 */
export function placedAs(name: string): string {
  return name.trim().split(/\s+/).join(' ').toLowerCase();
}

/**
 * What `item` goes by where it is sorted: what the api says it does
 * (`placed_as`, the same for "Tomates" and "tomate"), and its name for an
 * item kept from before the api said so.
 */
export function sortedAs(item: Pick<Item, 'name' | 'placed_as'>): string {
  return placedAs(item.placed_as ?? item.name);
}

/** The groceries: what there is to buy, and the aisles it is sorted into. */
export interface Sorted {
  items: Item[];
  aisles: Aisle[];
}

/** `groceries` with what waits said over their aisles. */
export function overAisles(groceries: Sorted, waiting: Waiting[]): Sorted {
  let { items, aisles } = groceries;
  waiting.forEach(({ write }) => {
    switch (write.kind) {
      case 'aisle.rename':
        aisles = aisles.map((aisle) =>
          aisle.id === write.id ? { ...aisle, name: write.name } : aisle
        );
        return;
      case 'aisle.remove':
        aisles = aisles.filter((aisle) => aisle.id !== write.id);
        // What was in it is in no aisle.
        items = items.map((item) => {
          if (item.aisle_id !== write.id) return item;
          const { aisle_id: _, ...rest } = item;
          return rest;
        });
        return;
      case 'aisles.order': {
        // Those it names first, as it orders them; the others after.
        const at = (aisle: Aisle) => {
          const index = write.ids.indexOf(aisle.id);
          return index < 0 ? write.ids.length : index;
        };
        aisles = aisles
          .map((aisle, index) => ({ aisle, index }))
          .sort((a, b) => at(a.aisle) - at(b.aisle) || a.index - b.index)
          .map(({ aisle }) => aisle);
        return;
      }
      case 'item.place': {
        // An aisle that is no more takes nothing.
        if (write.aisle !== null && !aisles.some((aisle) => aisle.id === write.aisle)) return;
        const name = placedAs(write.name);
        items = items.map((item) => {
          if (item.id !== write.item && sortedAs(item) !== name) return item;
          const { aisle_id: _, ...rest } = item;
          return write.aisle === null ? rest : { ...rest, aisle_id: write.aisle };
        });
        return;
      }
    }
  });
  return { items, aisles };
}

/** `tutorial` with what waits said over it. */
export function overTutorial(tutorial: Tutorial, waiting: Waiting[]): Tutorial {
  let shown = tutorial;
  waiting.forEach(({ write }) => {
    if (write.kind === 'tutorial.skip') {
      shown = { ...shown, skipped: true };
    } else if (write.kind === 'tutorial.restart') {
      shown = {
        steps: shown.steps.map((one) => ({ ...one, completed: false })),
        skipped: false,
        completed: false,
      };
    }
  });
  return shown;
}

/**
 * The commands that wait, read again each time this bundle changed them and
 * each time the container is back in front: a screen pushed on top may have
 * made one.
 */
export function useWaiting(): Waiting[] {
  const [waiting, setWaiting] = useState<Waiting[]>([]);

  useEffect(() => {
    const read = () => {
      void waitingWrites().then((now) =>
        setWaiting((had) => (JSON.stringify(had) === JSON.stringify(now) ? had : now))
      );
    };
    read();
    return onWaitingChange(read);
  }, []);

  useShown(changed);

  return waiting;
}
