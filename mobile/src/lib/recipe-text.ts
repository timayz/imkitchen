import type { Ingredient, RecipeSummary } from './api/recipes.js';
import { locale, t } from './i18n/index.js';
import { shownQuantity } from './recipe-form.js';

/** What a recipe says of itself in a line: its time, who it feeds. */
export function recipeMeta(recipe: RecipeSummary): string {
  const minutes = recipe.prep_minutes + recipe.cook_minutes;
  const serves = t(recipe.servings === 1 ? 'recipe.serves.one' : 'recipe.serves', {
    count: recipe.servings,
  });
  return minutes > 0 ? `${t('recipe.minutes', { minutes })} · ${serves}` : serves;
}

/** How much a recipe takes of an ingredient: `250 g`, `2`, nothing. */
export function ingredientAmount(ingredient: Ingredient): string {
  if (ingredient.quantity === undefined) return ingredient.unit ?? '';
  const quantity = shownQuantity(ingredient.quantity, locale() === 'fr' ? ',' : '.');
  return ingredient.unit ? `${quantity} ${ingredient.unit}` : quantity;
}
