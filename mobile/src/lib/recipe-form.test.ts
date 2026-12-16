import { describe, expect, it } from 'vitest';

import type { Recipe } from './api/recipes.js';
import {
  blankIngredient,
  blankStep,
  bodyOf,
  emptyForm,
  formOf,
  real,
  shownQuantity,
  whole,
} from './recipe-form.js';

const soup: Recipe = {
  id: 'r1',
  title: 'Soup',
  description: 'Warm.',
  ingredients: [
    { name: 'water', quantity: 1.5, unit: 'l' },
    { name: 'salt', note: 'to taste' },
  ],
  instructions: [{ text: 'Boil.', timer_minutes: 10 }, { text: 'Serve.' }],
  prep_minutes: 5,
  cook_minutes: 0,
  servings: 2,
  created_at: 1,
  updated_at: 2,
};

describe('whole', () => {
  it('is nothing when nothing was typed', () => {
    expect(whole('  ')).toBeUndefined();
  });

  it('is the number that was typed', () => {
    expect(whole(' 25 ')).toBe(25);
  });

  it('is what was typed when it is not a number, for the api to refuse', () => {
    expect(whole('a while')).toBe('a while');
    expect(whole('1.5')).toBe('1.5');
    expect(whole('-3')).toBe('-3');
  });
});

describe('real', () => {
  it('takes its decimals after a point or a comma', () => {
    expect(real('1.5')).toBe(1.5);
    expect(real('1,5')).toBe(1.5);
    expect(real('250')).toBe(250);
    expect(real(',5')).toBe(0.5);
  });

  it('is what was typed when it is not a number', () => {
    expect(real('a pinch')).toBe('a pinch');
    expect(real('1e3')).toBe('1e3');
    expect(real('')).toBeUndefined();
  });
});

describe('emptyForm', () => {
  it('is for four, with a row to start from', () => {
    const form = emptyForm();
    expect(form.servings).toBe('4');
    expect(form.ingredients).toHaveLength(1);
    expect(form.steps).toHaveLength(1);
  });
});

describe('formOf', () => {
  it('is the recipe as it stands', () => {
    const form = formOf(soup);
    expect(form).toMatchObject({
      title: 'Soup',
      description: 'Warm.',
      prepMinutes: '5',
      // No time is no time.
      cookMinutes: '',
      servings: '2',
    });
    expect(form.ingredients.map(({ quantity, unit, name }) => [quantity, unit, name])).toEqual([
      ['1.5', 'l', 'water'],
      ['', '', 'salt'],
    ]);
    expect(form.steps.map(({ text, timerMinutes }) => [text, timerMinutes])).toEqual([
      ['Boil.', '10'],
      ['Serve.', ''],
    ]);
  });

  it('gives every row a key of its own', () => {
    const form = formOf(soup);
    const keys = [...form.ingredients, ...form.steps].map((row) => row.key);
    expect(new Set(keys).size).toBe(keys.length);
  });

  it('leaves a row to type in when the recipe has none', () => {
    const form = formOf({ ...soup, ingredients: [], instructions: [] });
    expect(form.ingredients).toHaveLength(1);
    expect(form.steps).toHaveLength(1);
  });
});

describe('bodyOf', () => {
  it('is what the api reads back as the same recipe', () => {
    expect(bodyOf(formOf(soup)).body).toEqual({
      title: 'Soup',
      description: 'Warm.',
      ingredients: [
        { name: 'water', quantity: 1.5, unit: 'l', note: '' },
        { name: 'salt', quantity: undefined, unit: '', note: 'to taste' },
      ],
      instructions: [
        { text: 'Boil.', timer_minutes: 10 },
        { text: 'Serve.', timer_minutes: undefined },
      ],
      prep_minutes: 5,
      cook_minutes: undefined,
      servings: 2,
    });
  });

  it('has a step keep its picture by what the recipe knows it by', () => {
    const image = {
      small: { url: '/v1/images/400/s.webp', width: 400, height: 300 },
      large: { url: '/v1/images/1200/s.webp', width: 1200, height: 900 },
    };
    const pictured = { text: 'Serve.', image, image_id: 'use-1' };
    const form = formOf({ ...soup, instructions: [soup.instructions[0]!, pictured] });
    expect(form.steps.map(({ imageId, image, picture }) => [imageId, image, picture])).toEqual([
      ['', undefined, null],
      ['use-1', image, null],
    ]);
    // Wherever its row stands, and not once it was taken off.
    form.steps.reverse();
    expect(bodyOf(form).body.instructions).toEqual([
      { text: 'Serve.', image_id: 'use-1' },
      { text: 'Boil.', timer_minutes: 10 },
    ]);
    form.steps[0]!.imageId = '';
    expect(bodyOf(form).body.instructions[0]).toEqual({ text: 'Serve.' });
  });

  it('leaves the blank rows out and says which row each one sent is', () => {
    const form = emptyForm();
    const flour = { ...blankIngredient(), name: 'flour', quantity: '250', unit: 'g' };
    const bake = { ...blankStep(), text: 'Bake.', timerMinutes: '25' };
    form.ingredients = [blankIngredient(), flour, blankIngredient()];
    form.steps = [blankStep(), blankStep(), bake];
    const sent = bodyOf(form);
    expect(sent.body.ingredients).toEqual([{ name: 'flour', quantity: 250, unit: 'g', note: '' }]);
    expect(sent.body.instructions).toEqual([{ text: 'Bake.', timer_minutes: 25 }]);
    expect(sent.ingredientKeys).toEqual([flour.key]);
    expect(sent.stepKeys).toEqual([bake.key]);
  });

  it('sends a row that only holds a part of itself, for the api to refuse', () => {
    const form = emptyForm();
    form.ingredients = [{ ...blankIngredient(), quantity: 'two' }];
    expect(bodyOf(form).body.ingredients).toEqual([
      { name: '', quantity: 'two', unit: '', note: '' },
    ]);
  });
});

describe('shownQuantity', () => {
  it('is written the way the language writes decimals', () => {
    expect(shownQuantity(1.5, ',')).toBe('1,5');
    expect(shownQuantity(250, ',')).toBe('250');
    expect(shownQuantity(0.3333333, '.')).toBe('0.333');
  });
});
