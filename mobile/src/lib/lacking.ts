import type { RecipeSummary } from './api/recipes.js';
import { keep, kept } from './store.js';

/**
 * A recipe a dish lacks, written or imported from the form of the dish.
 * The form stays under the screen it opens for that, as it was left, and
 * every bundle is its own JS runtime: the screen leaves the recipe it made
 * here (`handOver`), and the form takes it when it is back in front
 * (`takeOver`), to pick it.
 *
 * The form names what it asks for (`asking`), and passes the name to the
 * screen (`for`): what another form asked, or the same one earlier, is not
 * taken for it.
 */

const KEY = 'dish.lacking';

interface Handed {
  asked: string;
  recipe: RecipeSummary;
}

/** A name for what a form asks now. */
export function asking(): string {
  return `${Date.now()}.${Math.random().toString(36).slice(2)}`;
}

/** Leaves `recipe` for the form that asked for it as `asked`. */
export function handOver(asked: string, recipe: RecipeSummary): Promise<void> {
  const handed: Handed = { asked, recipe };
  return keep(KEY, handed);
}

/** The recipe that was left for `asked`, once: `null` when none was. */
export async function takeOver(asked: string): Promise<RecipeSummary | null> {
  const handed = await kept<Handed>(KEY);
  if (handed?.asked !== asked || typeof handed.recipe?.id !== 'string') return null;
  await keep(KEY, null);
  return handed.recipe;
}
