import { command, create, read } from './client.js';

/**
 * The groceries of the user (`/v1/groceries/*`): what their list takes, as
 * it stands. The api works them out at every read: the ingredients of every
 * meal, for as many as it is cooked for, the same ones added up however
 * they are spelled (`Tomates`, `tomate`), by name. A thing is one item
 * whatever its recipes count it in, with an amount for each unit they
 * write, as they write it (`500 g, 0.5 kg, 2 cups`): no unit is turned
 * into another.
 *
 * What the user says of an item is kept by the api, and so is the same on
 * every device: that it is in the basket. It is said of the item as the list
 * then called for it, and holds for as long as it calls for that much.
 *
 * Where an item is in the user's store is kept by the api too, and lasts
 * across lists: the aisles are the user's own, in the order they walk
 * them, and an item put in one is there on every list that calls for it,
 * whatever it is counted in.
 */

/** One aisle of the user's store. */
export interface Aisle {
  id: string;
  name: string;
}

/** How much of an item the list calls for in one unit. */
export interface Amount {
  /** The same for the same thing in the same unit, whatever the list holds. */
  id: string;
  /**
   * What `quantity` counts, as the recipes write it (`g`, `kg`); left out
   * for the thing itself (`2 eggs`).
   */
  unit?: string;
  /** How much the list calls for; left out when no recipe says (`salt`). */
  quantity?: number;
  /** How much the user buys instead, in `unit`, when they said so. */
  adjusted_quantity?: number;
}

/** One thing to buy. */
export interface Item {
  /** The same for the same thing, whatever the list holds and whatever it is counted in. */
  id: string;
  name: string;
  /**
   * How much the list calls for, an amount for each unit the recipes
   * write. Never empty: an item no recipe says how much of (`salt`) has
   * one, without a `quantity`.
   */
  amounts: Amount[];
  /** In the basket, all of it. */
  checked: boolean;
  /**
   * What it goes by where it is sorted: the same for the same thing however
   * it is spelled. Compared, never shown.
   */
  placed_as?: string;
  /** The aisle the user put it in, one of `aisles`; left out for none. */
  aisle_id?: string;
}

export interface Groceries {
  /** What there is to buy, by name. */
  items: Item[];
  /** The aisles of the user, all of them, in the order they walk them. */
  aisles: Aisle[];
}

export function getGroceries(): Promise<Groceries> {
  return read<Groceries>(['groceries']);
}

/**
 * Puts the item in the basket (`checked`) or back among what is to buy. As
 * it already is changes nothing. Refused with `grocery_item_not_found` when
 * the list calls for no such item any more.
 */
export function checkItem(id: string, checked: boolean): Promise<void> {
  return command(checked ? 'PUT' : 'DELETE', ['groceries', 'items', id, 'check']);
}

/** How many items `checkItems` says at once: what the api takes. */
export const CHECKS_AT_ONCE = 200;

/**
 * Says of several items at once whether each is in the basket, in one
 * request: what was checked while the api could not be reached. An item the
 * list no longer calls for is left out by the api, which refuses nothing of
 * the others.
 */
export function checkItems(items: { id: string; checked: boolean }[]): Promise<void> {
  return command('PUT', ['groceries', 'checks'], { items });
}

/** How long the api lets the name of an aisle be. */
export const AISLE_NAME_MAX = 40;

/** How many aisles the api lets a user have. */
export const AISLES_MAX = 30;

/** Makes an aisle, after those there are, and answers it with its id. */
export function makeAisle(name: string): Promise<Aisle> {
  return create<Aisle>(['groceries', 'aisles'], { name });
}

export function renameAisle(id: string, name: string): Promise<void> {
  return command('PUT', ['groceries', 'aisles', id], { name });
}

/** Removes an aisle: what was in it is in no aisle, and still to buy. */
export function removeAisle(id: string): Promise<void> {
  return command('DELETE', ['groceries', 'aisles', id]);
}

/**
 * Puts the aisles in the order of `ids`, first to last. One left out comes
 * after those named, and an id that is no aisle's counts for nothing.
 */
export function orderAisles(ids: string[]): Promise<void> {
  return command('PUT', ['groceries', 'aisles'], { ids });
}

/**
 * Puts the item in the aisle `aisle`, `null` for none. It is said of what
 * the item is, whatever it is counted in: flour by weight and flour by the
 * cup go together.
 */
export function placeItem(id: string, aisle: string | null): Promise<void> {
  const thing = ['groceries', 'items', id, 'aisle'];
  return aisle === null ? command('DELETE', thing) : command('PUT', thing, { aisle_id: aisle });
}
