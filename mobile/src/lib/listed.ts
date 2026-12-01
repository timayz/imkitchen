import type { Entry } from './api/list.js';
import { type RecipeSummary, getRecipe } from './api/recipes.js';
import { holdListed, keepRecipe, keptRecipe } from './cooking.js';

/**
 * The recipes of the meals of the list, read whole and kept on the device
 * (`lib/cooking.ts`) each time the list is: what is planned can be cooked
 * without a connection, opened before or not.
 */

/** The recipes `entries` are made of, each once. */
function recipesOf(entries: Entry[]): RecipeSummary[] {
  const found = new Map<string, RecipeSummary>();
  entries.forEach((entry) => {
    const recipes = entry.plat ? entry.plat.recipes : entry.recipe ? [entry.recipe] : [];
    recipes.forEach((recipe) => found.set(recipe.id, recipe));
  });
  return [...found.values()];
}

/**
 * Keeps the recipes of `entries` as the api says them: those the device
 * does not keep as they now stand are read, one after the other. Stops at
 * the first the api does not answer for: the next read of the list goes on.
 */
export async function keepListed(entries: Entry[]): Promise<void> {
  const recipes = recipesOf(entries);
  await holdListed(recipes.map((recipe) => recipe.id));
  try {
    for (let index = 0; index < recipes.length; index++) {
      const listed = recipes[index]!;
      const kept = await keptRecipe(listed.id);
      if (kept === null || kept.updated_at !== listed.updated_at) {
        await keepRecipe(await getRecipe(listed.id), true);
      }
    }
  } catch {
    // Read the next time the list is.
  }
}
