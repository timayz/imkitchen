import { command, read } from './client.js';

/**
 * The groceries of the user (`/v1/groceries/*`): what their list takes, as
 * it stands. The api works them out at every read: the ingredients of every
 * meal, for as many as it is cooked for, the same ones added up across the
 * units of one kind (`500 g` and `0.5 kg`), by name.
 *
 * What the user says of an item is kept by the api, and so is the same on
 * every device: that it is in the basket. It is said of the item as the list
 * then called for it, and holds for as long as it calls for that much.
 */

/** One thing to buy. */
export interface Item {
  /** The same for the same thing in the same kind of unit, whatever the list holds. */
  id: string;
  name: string;
  /**
   * What `quantity` counts, the unit it reads best in (`kg` from 1000 g
   * up); left out for the thing itself (`2 eggs`).
   */
  unit?: string;
  /** How much the list calls for; left out when no recipe says (`salt`). */
  quantity?: number;
  /** How much the user buys instead, in `unit`, when they said so. */
  adjusted_quantity?: number;
  /** In the basket. */
  checked: boolean;
}

export interface Groceries {
  /** What there is to buy, by name. */
  items: Item[];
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
