import { command, create, read } from './client.js';
import type { Plat } from './plats.js';
import type { RecipeSummary, Typed } from './recipes.js';

/**
 * The list of the user (`/v1/list/*`): the meals they plan to cook, generated
 * from their recipes and their dishes or picked by hand. A user has one
 * list, there from the start, empty.
 *
 * A meal is a recipe or a dish (a "plat" to the api), cooked for so many
 * people. The same one may be planned more than once, so an entry has an id
 * of its own. The list holds nothing of its meals: it shows each as it now
 * stands, and one that is deleted leaves it.
 *
 * The list reads as the last command left it.
 */

/** A meal of the list: `recipe` or `plat` says what is cooked, one of the two. */
export interface Entry {
  id: string;
  /** How many people it is cooked for. */
  servings: number;
  recipe?: RecipeSummary;
  plat?: Plat;
}

export interface List {
  /** The meals, in the order they were planned. */
  entries: Entry[];
}

/** A meal to plan: a recipe of the user or one of their dishes, one of the two. */
export interface EntryBody {
  recipe_id?: string;
  plat_id?: string;
  /** As it was typed; left out, as many as the settings of the user say. */
  servings?: Typed;
}

export function getList(): Promise<List> {
  return read<List>(['list']);
}

/** How many a list is generated with, for this once: as they were typed. */
export interface GenerateBody {
  /** Left out, as many meals as the settings of the user say. */
  meals?: Typed;
  /** Left out, each for as many as the settings of the user say. */
  servings?: Typed;
}

/**
 * Draws the list anew, as the settings of the user say but for what `body`
 * says otherwise, in place of what it held, and answers it. Refused with
 * `nothing_to_generate` when the user has nothing to draw from.
 */
export function generateList(body: GenerateBody = {}): Promise<List> {
  return create<List>(['list', 'generate'], body);
}

/** Puts a meal on the list, after those it holds. */
export function addEntry(body: EntryBody): Promise<Entry> {
  return create<Entry>(['list', 'entries'], body);
}

/** Sets the entry to what `body` says, as a whole, in the place it has. */
export function replaceEntry(id: string, body: EntryBody): Promise<void> {
  return command('PUT', ['list', 'entries', id], body);
}

/** Takes the meal off the list. Its recipe or its dish stays. */
export function removeEntry(id: string): Promise<void> {
  return command('DELETE', ['list', 'entries', id]);
}
