import type { Plat } from './api/plats.js';
import type { Ingredient, RecipeSummary } from './api/recipes.js';
import { locale, t } from './i18n/index.js';
import { shownQuantity } from './recipe-form.js';

/** What a recipe says of itself in a line: its time, who it feeds. */
export function recipeMeta(recipe: RecipeSummary): string {
  const minutes = recipe.prep_minutes + recipe.cook_minutes;
  const feeds = serves(recipe.servings);
  return minutes > 0 ? `${t('recipe.minutes', { minutes })} · ${feeds}` : feeds;
}

/** How much a recipe takes of an ingredient: `250 g`, `2`, nothing. */
export function ingredientAmount(ingredient: Ingredient): string {
  if (ingredient.quantity === undefined) return ingredient.unit ?? '';
  const quantity = shownQuantity(ingredient.quantity, locale() === 'fr' ? ',' : '.');
  return ingredient.unit ? `${quantity} ${ingredient.unit}` : quantity;
}

/** The most a meal is cooked for, as the api has it. */
const MAX_SERVINGS = 1000;

/** For how many an address says a recipe is cooked: `undefined` when it says nothing sound. */
export function servingsOf(param: string | undefined): number | undefined {
  const servings = Number((param ?? '').trim() || NaN);
  return Number.isInteger(servings) && servings >= 1 && servings <= MAX_SERVINGS
    ? servings
    : undefined;
}

/**
 * How many a recipe written for `written` people feeds once it is made for
 * `asked`: it is made whole times, never less than once, as the api buys
 * for it. One for 2 is made twice for 3, and feeds 4.
 */
export function feeds(written: number, asked: number): number {
  if (written <= 0) return asked;
  return Math.max(1, Math.ceil(asked / written)) * written;
}

/**
 * What a recipe written for `written` people takes when it is cooked for
 * `cooked`, in the order it lists it: to two decimals, as `app` shows it.
 */
export function takenFor(ingredients: Ingredient[], written: number, cooked: number): Ingredient[] {
  if (written <= 0 || written === cooked) return ingredients;
  return ingredients.map((ingredient) =>
    ingredient.quantity === undefined
      ? ingredient
      : {
          ...ingredient,
          quantity: Math.round(((ingredient.quantity * cooked) / written) * 100) / 100,
        }
  );
}

/** How many recipes a dish is made of: `3 recipes`, `1 recipe`, `No recipe`. */
export function recipesCount(count: number): string {
  if (count === 0) return t('dish.recipes_count.none');
  return t(count === 1 ? 'dish.recipes_count.one' : 'dish.recipes_count', { count });
}

/** What a dish is made of, in a line: the titles of its recipes. */
export function madeOf(plat: Plat): string {
  return plat.recipes.map((recipe) => recipe.title).join(' · ');
}

/** How many people a meal is cooked for: `Serves 4`. */
export function serves(count: number): string {
  return t(count === 1 ? 'recipe.serves.one' : 'recipe.serves', { count });
}
