import type { Ingredient } from '../lib/api/recipes.js';
import { t } from '../lib/i18n/index.js';
import { ingredientAmount } from '../lib/recipe-text.js';
import './Uses.css';

/** The ingredients a step uses, among those of its recipe: those the api says it names. */
export function usedBy(step: { ingredients?: number[] }, ingredients: Ingredient[]): Ingredient[] {
  return (step.ingredients ?? [])
    .map((place) => ingredients[place])
    .filter((ingredient): ingredient is Ingredient => ingredient !== undefined);
}

export interface UsesProps {
  id: string;
  /** What the step takes, in the order the recipe lists it. */
  ingredients: Ingredient[];
  /** Read from across the counter: the recipe being cooked. */
  large?: boolean;
}

/**
 * How much a step takes of what it names, next to it: nobody scrolls back
 * to the ingredients with their hands in the dough. Nothing for a step that
 * names none.
 */
export function Uses({ id, ingredients, large }: UsesProps) {
  if (ingredients.length === 0) return null;
  const part = (name: string) => (large ? `${name} ${name}--large` : name);
  return (
    <view id={id} className="uses" accessibility-label={t('recipe.uses')}>
      {ingredients.map((ingredient, index) => {
        const amount = ingredientAmount(ingredient);
        return (
          <view key={index} className={part('uses__chip')}>
            {amount !== '' && <text className={part('uses__amount')}>{amount}</text>}
            <text className={part('uses__name')}>{ingredient.name}</text>
          </view>
        );
      })}
    </view>
  );
}
