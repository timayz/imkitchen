import { beforeEach, describe, expect, it, vi } from 'vitest';

const { store, cancel } = vi.hoisted(() => ({ store: new Map<string, string>(), cancel: vi.fn() }));
vi.mock('sparkling-storage', () => ({
  getItem: (asked: { key: string }, answer: (res: unknown) => void) =>
    answer({ code: 1, data: { data: store.get(asked.key) } }),
  setItem: (asked: { key: string; data: string }, answer: (res: unknown) => void) => {
    store.set(asked.key, asked.data);
    answer({ code: 1 });
  },
}));
vi.mock('sparkling-timer-alarm', () => ({ schedule: vi.fn(), cancel }));

import type { Recipe } from './api/recipes.js';
import {
  beingCooked,
  claimKitchen,
  cookingOf,
  endCooking,
  forgetRecipe,
  holdListed,
  keepRecipe,
  keptRecipe,
  keptRecipes,
  saveCooking,
} from './cooking.js';

function recipe(id: string): Recipe {
  return {
    id,
    title: `Recipe ${id}`,
    ingredients: [],
    instructions: [{ text: 'Boil.', timer_minutes: 10 }, { text: 'Serve.' }],
    prep_minutes: 0,
    cook_minutes: 0,
    servings: 2,
    created_at: 1,
    updated_at: 1,
  };
}

const onStepTwo = { step: 1, timers: { 0: 5_000 }, title: 'Recipe a', steps: 2 };

beforeEach(() => {
  store.clear();
  cancel.mockReset();
});

describe('cooking', () => {
  it('keeps the recipes that were read, the last read first', async () => {
    await keepRecipe(recipe('a'));
    await keepRecipe(recipe('b'));
    await keepRecipe({ ...recipe('a'), title: 'Rewritten' });
    expect((await keptRecipes()).map((one) => one.title)).toEqual(['Rewritten', 'Recipe b']);
    expect(await keptRecipe('c')).toBeNull();
  });

  it('lets go of the recipes read longest ago, but not of one being cooked', async () => {
    await keepRecipe(recipe('cooked'));
    await saveCooking('cooked', onStepTwo);
    await keepRecipe(recipe('old'));
    for (let n = 0; n < 30; n++) await keepRecipe(recipe(`r${n}`));
    expect(await keptRecipe('old')).toBeNull();
    expect(await keptRecipe('cooked')).not.toBeNull();
    expect(await keptRecipe('r0')).not.toBeNull();
    expect(await keptRecipes()).toHaveLength(31);
  });

  it('keeps the recipes of the list for as long as they are on it, behind those that were read', async () => {
    await holdListed(['listed']);
    await keepRecipe(recipe('read'));
    // Read for the list, not by the user: it does not come first.
    await keepRecipe(recipe('listed'), true);
    expect((await keptRecipes()).map((one) => one.id)).toEqual(['read', 'listed']);
    for (let n = 0; n < 30; n++) await keepRecipe(recipe(`r${n}`));
    expect(await keptRecipe('read')).toBeNull();
    expect(await keptRecipe('listed')).not.toBeNull();

    // Off the list, it goes with the others.
    await holdListed([]);
    await keepRecipe(recipe('last'));
    expect(await keptRecipe('listed')).toBeNull();
  });

  it('keeps where the user is in each recipe they cook', async () => {
    expect(await cookingOf('a')).toBeNull();
    await saveCooking('a', onStepTwo);
    await saveCooking('b', { step: 0, timers: {}, title: 'Recipe b', steps: 3 });
    await saveCooking('a', { ...onStepTwo, step: 0 });
    expect(await cookingOf('a')).toEqual({ ...onStepTwo, step: 0 });
    expect((await beingCooked()).map((one) => one.id)).toEqual(['a', 'b']);
  });

  it('keeps nothing of a cooking that is over, and none of its timers rings', async () => {
    await keepRecipe(recipe('a'));
    await saveCooking('a', onStepTwo);
    await endCooking('a');
    expect(await cookingOf('a')).toBeNull();
    expect(await beingCooked()).toEqual([]);
    expect(cancel.mock.calls.map(([asked]) => asked)).toEqual([{ id: 'cooking:a:0' }]);
    // The recipe stays, to be cooked again.
    expect(await keptRecipe('a')).not.toBeNull();
  });

  it('keeps nothing of a recipe that no longer exists', async () => {
    await keepRecipe(recipe('a'));
    await saveCooking('a', onStepTwo);
    await forgetRecipe('a');
    expect(await keptRecipe('a')).toBeNull();
    expect(await keptRecipes()).toEqual([]);
    expect(await beingCooked()).toEqual([]);
    expect(cancel).toHaveBeenCalledOnce();
  });

  it('leaves what it keeps to the same user, and none of it to another', async () => {
    await claimKitchen('u1');
    await keepRecipe(recipe('a'));
    await keepRecipe(recipe('b'));
    await saveCooking('a', onStepTwo);
    store.set('groceries.items', '[]');
    store.set('groceries.waiting', '{}');

    await claimKitchen('u1');
    expect(await keptRecipes()).toHaveLength(2);
    expect(await beingCooked()).toHaveLength(1);
    expect(store.get('groceries.items')).toBe('[]');

    await claimKitchen('u2');
    expect(await keptRecipes()).toEqual([]);
    expect(await beingCooked()).toEqual([]);
    expect(store.get('groceries.items')).toBe('');
    expect(store.get('groceries.waiting')).toBe('');
    expect(cancel).toHaveBeenCalledOnce();
  });
});
