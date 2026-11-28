import type { Recipe, RecipeBody, Typed } from './api/recipes.js';

/**
 * The form a recipe is written with, as it is typed: every field is text.
 * An ingredient and a step are a row each; the rows left blank are not part
 * of the recipe.
 *
 * What was typed goes to the api as it was typed: a number it cannot read
 * as one is sent as the text it is, for the api to refuse. The app decides
 * nothing of what a recipe may hold.
 */

export interface IngredientRow {
  /** Tells the row from the others while the form lives. */
  key: number;
  quantity: string;
  unit: string;
  name: string;
}

export interface StepRow {
  key: number;
  text: string;
  timerMinutes: string;
}

export interface RecipeForm {
  title: string;
  description: string;
  prepMinutes: string;
  cookMinutes: string;
  servings: string;
  ingredients: IngredientRow[];
  steps: StepRow[];
}

let lastKey = 0;

export function blankIngredient(): IngredientRow {
  return { key: ++lastKey, quantity: '', unit: '', name: '' };
}

export function blankStep(): StepRow {
  return { key: ++lastKey, text: '', timerMinutes: '' };
}

/**
 * The form of a recipe that is not written yet: for four, as the api takes
 * an imported one to be, with a row to start from.
 */
export function emptyForm(): RecipeForm {
  return {
    title: '',
    description: '',
    prepMinutes: '',
    cookMinutes: '',
    servings: '4',
    ingredients: [blankIngredient()],
    steps: [blankStep()],
  };
}

/** A quantity as it is typed: no more decimals than it has. */
function typedQuantity(quantity: number | undefined): string {
  return quantity === undefined ? '' : String(quantity);
}

/** The form of `recipe`, as it stands. */
export function formOf(recipe: Recipe): RecipeForm {
  // No time is no time, not zero minutes.
  const minutes = (value: number) => (value > 0 ? String(value) : '');
  const ingredients = recipe.ingredients.map((one) => ({
    key: ++lastKey,
    quantity: typedQuantity(one.quantity),
    unit: one.unit ?? '',
    name: one.name,
  }));
  const steps = recipe.instructions.map((one) => ({
    key: ++lastKey,
    text: one.text,
    timerMinutes: one.timer_minutes === undefined ? '' : String(one.timer_minutes),
  }));
  return {
    title: recipe.title,
    description: recipe.description ?? '',
    prepMinutes: minutes(recipe.prep_minutes),
    cookMinutes: minutes(recipe.cook_minutes),
    servings: String(recipe.servings),
    ingredients: ingredients.length > 0 ? ingredients : [blankIngredient()],
    steps: steps.length > 0 ? steps : [blankStep()],
  };
}

/** Minutes, people: nothing when nothing was typed. */
export function whole(typed: string): Typed | undefined {
  const text = typed.trim();
  if (text === '') return undefined;
  return /^\d+$/.test(text) ? Number(text) : text;
}

/** A quantity, its decimals after a point or a comma. */
export function real(typed: string): Typed | undefined {
  const text = typed.trim();
  if (text === '') return undefined;
  const read = /^\d*[.,]?\d+$|^\d+[.,]$/.test(text) ? Number(text.replace(',', '.')) : NaN;
  return Number.isFinite(read) ? read : text;
}

function blank(...typed: string[]): boolean {
  return typed.every((text) => text.trim() === '');
}

/** What the api is sent of a form, and which row each thing it holds is. */
export interface Sent {
  body: RecipeBody;
  /** The key of the row `ingredients[i]` of the body was typed in. */
  ingredientKeys: number[];
  /** The key of the row `instructions[i]` of the body was typed in. */
  stepKeys: number[];
}

/** The body of `POST /v1/recipes` and of `PUT /v1/recipes/{id}`. */
export function bodyOf(form: RecipeForm): Sent {
  const ingredients = form.ingredients.filter((row) => !blank(row.quantity, row.unit, row.name));
  const steps = form.steps.filter((row) => !blank(row.text, row.timerMinutes));
  return {
    body: {
      title: form.title,
      description: form.description,
      ingredients: ingredients.map((row) => ({
        name: row.name,
        quantity: real(row.quantity),
        unit: row.unit,
      })),
      instructions: steps.map((row) => ({
        text: row.text,
        timer_minutes: whole(row.timerMinutes),
      })),
      prep_minutes: whole(form.prepMinutes),
      cook_minutes: whole(form.cookMinutes),
      servings: whole(form.servings),
    },
    ingredientKeys: ingredients.map((row) => row.key),
    stepKeys: steps.map((row) => row.key),
  };
}

/** How much a recipe takes of a thing, as it is read: `1.5`, `250`. */
export function shownQuantity(quantity: number, decimal: string): string {
  // The api keeps what was given: no more than three decimals are shown.
  const rounded = Math.round(quantity * 1000) / 1000;
  return String(rounded).replace('.', decimal);
}
