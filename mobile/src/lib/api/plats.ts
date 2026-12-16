import { command, create, read } from './client.js';
import type { RecipeSummary } from './recipes.js';

/**
 * The dishes of the user (`/v1/plats/*`, a dish is a "plat" to the api):
 * each a name, and the recipes of theirs it is composed of, in the order
 * they are served. A dish holds nothing of its recipes: it shows each as
 * the recipe now stands, and a recipe that is deleted leaves it.
 *
 * One dish reads as the last command left it. The list follows a moment
 * later.
 */

/** The most recipes a dish is composed of, as the api bounds them. */
export const MAX_RECIPES = 20;

export interface Plat {
  id: string;
  name: string;
  /** The recipes it is made of, in the order they are served. */
  recipes: RecipeSummary[];
  /** Unix seconds. */
  created_at: number;
  updated_at: number;
}

/** A page of the list, the most recent first. */
export interface PlatPage {
  plats: Plat[];
  /** What `after` takes to read the page that follows; left out on the last one. */
  next?: string;
}

/** Everything a dish is: what composing one and recomposing one take. */
export interface PlatBody {
  name: string;
  /** Recipes of the user, none twice, in the order they are served. */
  recipe_ids: string[];
}

/** A page of the dishes `q` is found in the name of, all of them without it. */
export function listPlats(asked: { q?: string; after?: string } = {}): Promise<PlatPage> {
  return read<PlatPage>(['plats'], { q: asked.q, after: asked.after });
}

export function getPlat(id: string): Promise<Plat> {
  return read<Plat>(['plats', id]);
}

export function createPlat(body: PlatBody): Promise<Plat> {
  return create<Plat>(['plats'], body);
}

/** Sets the dish to what `body` says, as a whole. */
export function editPlat(id: string, body: PlatBody): Promise<void> {
  return command('PUT', ['plats', id], body);
}

/**
 * Adds the recipe to the dish, served last. One the dish is already made of
 * changes nothing.
 */
export function addRecipeToPlat(id: string, recipeId: string): Promise<void> {
  return command('POST', ['plats', id, 'recipes'], { recipe_id: recipeId });
}

/** The recipes it was made of stay. */
export function deletePlat(id: string): Promise<void> {
  return command('DELETE', ['plats', id]);
}
