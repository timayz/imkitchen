import { render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { open, close, kept, choose } = vi.hoisted(() => ({
  open: vi.fn(),
  close: vi.fn(),
  kept: new Map<string, string>(),
  choose: vi.fn(),
}));
vi.mock('sparkling-navigation', () => ({ open, close }));
vi.mock('sparkling-picture', () => ({ choose }));
vi.mock('sparkling-storage', () => ({
  getItem: (asked: { key: string }, answer: (res: unknown) => void) =>
    answer({ code: 1, data: { data: kept.get(asked.key) } }),
  setItem: (asked: { key: string; data: string }, answer: (res: unknown) => void) => {
    kept.set(asked.key, asked.data);
    answer({ code: 1 });
  },
}));
vi.mock('../../lib/secure-store.js', () => ({
  secretGet: vi.fn(async () => null),
  secretSet: vi.fn(async () => {}),
  secretRemove: vi.fn(async () => {}),
}));

import { forgetSessionInMemory } from '../../lib/session.js';
import { answer, asked, find, refusal, tap, type } from '../../test/screen.js';
import { App } from './App.js';

const soup = {
  id: 'r1',
  title: 'Soup',
  description: 'Warm.',
  ingredients: [{ name: 'water', quantity: 1.5, unit: 'l' }, { name: 'salt' }],
  instructions: [{ text: 'Boil.', timer_minutes: 10 }],
  prep_minutes: 5,
  cook_minutes: 0,
  servings: 2,
  image: {
    small: { url: '/v1/images/400/a.webp', width: 400, height: 300 },
    large: { url: '/v1/images/1200/a.webp', width: 1200, height: 900 },
  },
  created_at: 1,
  updated_at: 2,
};

/** The start of a JPEG. */
const jpeg = { base64: '/9j/4A==', mimeType: 'image/jpeg', width: 4, height: 3 };

const fetchMock = vi.fn<typeof fetch>();

/** The picker hands `picture` over, or nothing when the user left it. */
function picks(picture: typeof jpeg | null) {
  choose.mockImplementation((_asked: unknown, done: (res: unknown) => void) =>
    done({ code: 1, msg: 'ok', picture })
  );
}

beforeEach(() => {
  open.mockReset();
  open.mockImplementation((_asked: unknown, done: (res: { code: number }) => void) =>
    done({ code: 1 })
  );
  close.mockReset();
  choose.mockReset();
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US', os: 'android' };
});

afterEach(() => vi.unstubAllGlobals());

describe('recipe form, a new recipe', () => {
  it('writes the recipe, then gives it its picture, and makes way for it', async () => {
    render(<App />);
    expect(find('edit-title')!.textContent).toBe('New recipe');
    type('edit-recipe-title', 'Pancakes');
    type('edit-prep', '10');
    type('edit-ingredient-0-quantity', '250');
    type('edit-ingredient-0-unit', 'g');
    type('edit-ingredient-0-name', 'flour');
    tap('edit-ingredient-add');
    type('edit-ingredient-1-name', 'eggs');
    type('edit-ingredient-1-note', 'beaten');
    tap('edit-ingredient-add');
    type('edit-step-0-text', 'Mix.');
    tap('edit-step-add');
    type('edit-step-1-text', 'Rest.');
    type('edit-step-1-timer', '30');

    picks(jpeg);
    tap('edit-picture-choose');
    await waitFor(() => expect(find('edit-picture')).not.toBeNull());
    expect(find('edit-picture')!.getAttribute('src')).toBe('data:image/jpeg;base64,/9j/4A==');
    expect(choose.mock.calls[0]![0]).toEqual({ maxSize: 1600, quality: 85 });

    fetchMock.mockResolvedValueOnce(answer(201, { id: 'r9' }));
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('edit-save');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());

    const [written, pictured] = asked(fetchMock);
    expect([written!.method, written!.url]).toEqual(['POST', 'http://api.test/v1/recipes']);
    expect(written!.body).toEqual({
      title: 'Pancakes',
      description: '',
      // The row left blank is left out.
      ingredients: [
        { name: 'flour', quantity: 250, unit: 'g', note: '' },
        { name: 'eggs', unit: '', note: 'beaten' },
      ],
      instructions: [{ text: 'Mix.' }, { text: 'Rest.', timer_minutes: 30 }],
      prep_minutes: 10,
      servings: 4,
    });
    expect([pictured!.method, pictured!.url]).toEqual([
      'PUT',
      'http://api.test/v1/recipes/r9/image',
    ]);
    expect(pictured!.headers['Content-Type']).toBe('image/jpeg');
    expect(Array.from(new Uint8Array(pictured!.body as ArrayBuffer))).toEqual([
      0xff, 0xd8, 0xff, 0xe0,
    ]);

    const { scheme, options } = open.mock.calls[0]![0];
    expect(scheme).toContain('bundle=recipe.lynx.bundle');
    expect(scheme).toContain('id=r9');
    expect(options.replace).toBe(true);
    expect(kept.get('changed.recipes')).toBeTruthy();
  });

  it('says what the api refuses under the field and under the row', async () => {
    const { container } = render(<App />);
    type('edit-ingredient-0-quantity', 'two');
    tap('edit-ingredient-add');
    type('edit-ingredient-1-name', 'eggs');
    type('edit-ingredient-1-quantity', '0');
    fetchMock.mockResolvedValue(
      refusal(422, 'validation_failed', 'Some fields are not valid.', [
        { field: 'title', code: 'too_short', message: 'This is required.' },
        { field: 'ingredients[1].quantity', code: 'out_of_range', message: 'Too little.' },
      ])
    );
    tap('edit-save');
    await waitFor(() => expect(find('edit-error')).not.toBeNull());
    expect(find('edit-error')!.textContent).toBe('Some fields are not valid.');
    const said = [...container.querySelectorAll('.field__error')].map((el) => el.textContent);
    expect(said).toEqual(['This is required.', 'Too little.']);
    // Under the second row, the one it was typed in.
    const rows = container.querySelectorAll('.edit__row');
    expect(rows[0]!.querySelector('.field__error')).toBeNull();
    expect(rows[1]!.querySelector('.field__error')!.textContent).toBe('Too little.');
    expect(open).not.toHaveBeenCalled();
  });

  it('keeps the recipe when its picture is refused, and does not write it twice', async () => {
    render(<App />);
    type('edit-recipe-title', 'Pancakes');
    picks(jpeg);
    tap('edit-picture-choose');
    await waitFor(() => expect(find('edit-picture')).not.toBeNull());

    fetchMock.mockResolvedValueOnce(answer(201, { id: 'r9' }));
    fetchMock.mockResolvedValueOnce(refusal(422, 'image_too_large', 'This picture is too heavy.'));
    tap('edit-save');
    await waitFor(() => expect(find('edit-picture-error')).not.toBeNull());
    expect(find('edit-picture-error')!.textContent).toBe(
      'The recipe is saved, without the picture. This picture is too heavy.'
    );
    expect(open).not.toHaveBeenCalled();
    expect(kept.get('changed.recipes')).toBeTruthy();

    // Saved again without it: the recipe is rewritten, not written anew.
    tap('edit-picture-remove');
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('edit-save');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    const sent = asked(fetchMock);
    expect(sent).toHaveLength(3);
    expect([sent[2]!.method, sent[2]!.url]).toEqual(['PUT', 'http://api.test/v1/recipes/r9']);
    expect(open.mock.calls[0]![0].scheme).toContain('id=r9');
  });

  it('gives a step the picture chosen for it, at the place the step has', async () => {
    render(<App />);
    type('edit-recipe-title', 'Pancakes');
    // A row left blank above it: the step is the first of the recipe.
    tap('edit-step-add');
    type('edit-step-1-text', 'Mix.');
    expect(find('edit-step-1-picture')).toBeNull();
    expect(find('edit-step-1-picture-choose')!.textContent).toBe('Add a picture to this step');
    picks(jpeg);
    tap('edit-step-1-picture-choose');
    await waitFor(() => expect(find('edit-step-1-picture')).not.toBeNull());
    expect(find('edit-step-1-picture')!.getAttribute('src')).toBe(
      'data:image/jpeg;base64,/9j/4A=='
    );
    expect(find('edit-step-0-picture')).toBeNull();
    // Unchosen, and chosen again.
    tap('edit-step-1-picture-remove');
    expect(find('edit-step-1-picture')).toBeNull();
    tap('edit-step-1-picture-choose');
    await waitFor(() => expect(find('edit-step-1-picture')).not.toBeNull());

    fetchMock.mockResolvedValueOnce(answer(201, { id: 'r9' }));
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('edit-save');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    const [written, pictured] = asked(fetchMock);
    expect((written!.body as { instructions: unknown }).instructions).toEqual([{ text: 'Mix.' }]);
    expect([pictured!.method, pictured!.url]).toEqual([
      'PUT',
      'http://api.test/v1/recipes/r9/instructions/0/image',
    ]);
    expect(pictured!.headers['Content-Type']).toBe('image/jpeg');
  });

  it('keeps the recipe and the pictures the api took when one of a step is refused', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    render(<App />);
    type('edit-recipe-title', 'Pancakes');
    type('edit-step-0-text', 'Mix.');
    tap('edit-step-add');
    type('edit-step-1-text', 'Rest.');
    picks(jpeg);
    tap('edit-step-0-picture-choose');
    await waitFor(() => expect(find('edit-step-0-picture')).not.toBeNull());
    tap('edit-step-1-picture-choose');
    await waitFor(() => expect(find('edit-step-1-picture')).not.toBeNull());

    const image = {
      small: { url: '/v1/images/400/s.webp', width: 4, height: 3 },
      large: { url: '/v1/images/1200/s.webp', width: 4, height: 3 },
    };
    fetchMock.mockResolvedValueOnce(answer(201, { id: 'r9' }));
    fetchMock.mockResolvedValueOnce(answer(204));
    fetchMock.mockResolvedValueOnce(refusal(422, 'image_too_large', 'This picture is too heavy.'));
    // The recipe as the api then has it.
    const mixed = { text: 'Mix.', image, image_id: 'use-1' };
    fetchMock.mockResolvedValueOnce(
      answer(200, { ...soup, id: 'r9', instructions: [mixed, { text: 'Rest.' }] })
    );
    tap('edit-save');
    await waitFor(() => expect(find('edit-picture-error')).not.toBeNull());
    expect(open).not.toHaveBeenCalled();
    // The first step shows the picture the api took, the second the one
    // that is still to send.
    expect(find('edit-step-0-picture')!.getAttribute('src')).toBe(
      'http://api.test/v1/images/400/s.webp'
    );
    expect(find('edit-step-1-picture')!.getAttribute('src')).toContain('data:image/jpeg');

    // Saved again: the first step keeps its picture, the second is sent
    // its own again.
    fetchMock.mockResolvedValue(answer(204));
    tap('edit-save');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    const sent = asked(fetchMock);
    expect(sent.slice(4).map((one) => [one.method, one.url])).toEqual([
      ['PUT', 'http://api.test/v1/recipes/r9'],
      ['PUT', 'http://api.test/v1/recipes/r9/instructions/1/image'],
    ]);
    expect((sent[4]!.body as { instructions: unknown }).instructions).toEqual([
      { text: 'Mix.', image_id: 'use-1' },
      { text: 'Rest.' },
    ]);
  });

  it('leaves the picture as it is when the picker is left', async () => {
    render(<App />);
    picks(null);
    tap('edit-picture-choose');
    await waitFor(() => expect(choose).toHaveBeenCalledOnce());
    expect(find('edit-picture')).toBeNull();
    expect(find('edit-picture-not-chosen')).toBeNull();
  });

  it('says so when the picker cannot hand the picture over', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    render(<App />);
    choose.mockImplementation((_asked: unknown, done: (res: unknown) => void) =>
      done({ code: 0, msg: 'not a picture', picture: null })
    );
    tap('edit-picture-choose');
    await waitFor(() => expect(find('edit-picture-not-chosen')).not.toBeNull());
  });
});

describe('recipe form, a recipe rewritten', () => {
  beforeEach(() => {
    lynx.__globalProps = { language: 'en-US', os: 'android', pageQuery: { id: 'r1' } };
  });

  async function opened() {
    fetchMock.mockResolvedValueOnce(answer(200, soup));
    const rendered = render(<App />);
    await waitFor(() => expect(find('edit-save')).not.toBeNull());
    return rendered;
  }

  it('opens on the recipe as it stands', async () => {
    await opened();
    expect(find('edit-title')!.textContent).toBe('Edit the recipe');
    expect(asked(fetchMock)[0]!.url).toBe('http://api.test/v1/recipes/r1');
    const value = (id: string) => find(id)!.getAttribute('value');
    expect(value('edit-recipe-title')).toBe('Soup');
    expect(value('edit-prep')).toBe('5');
    expect(value('edit-cook')).toBe('');
    expect(value('edit-ingredient-0-quantity')).toBe('1.5');
    expect(value('edit-ingredient-1-name')).toBe('salt');
    expect(value('edit-step-0-timer')).toBe('10');
    expect(find('edit-picture')!.getAttribute('src')).toBe('http://api.test/v1/images/400/a.webp');
  });

  it('rewrites the recipe as a whole and goes back to it', async () => {
    await opened();
    type('edit-recipe-title', 'Hot soup');
    tap('edit-ingredient-1-remove');
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('edit-save');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    const sent = asked(fetchMock);
    expect(sent).toHaveLength(2);
    expect([sent[1]!.method, sent[1]!.url]).toEqual(['PUT', 'http://api.test/v1/recipes/r1']);
    expect(sent[1]!.body).toEqual({
      title: 'Hot soup',
      description: 'Warm.',
      ingredients: [{ name: 'water', quantity: 1.5, unit: 'l', note: '' }],
      instructions: [{ text: 'Boil.', timer_minutes: 10 }],
      prep_minutes: 5,
      servings: 2,
    });
    expect(open).not.toHaveBeenCalled();
  });

  it('has a step keep its picture, or lose it when asked to', async () => {
    const image = {
      small: { url: '/v1/images/400/s.webp', width: 400, height: 300 },
      large: { url: '/v1/images/1200/s.webp', width: 1200, height: 900 },
    };
    const boiled = { text: 'Boil.', timer_minutes: 10, image, image_id: 'use-1' };
    const served = { text: 'Serve.', image, image_id: 'use-2' };
    fetchMock.mockResolvedValueOnce(answer(200, { ...soup, instructions: [boiled, served] }));
    render(<App />);
    await waitFor(() => expect(find('edit-save')).not.toBeNull());
    expect(find('edit-step-0-picture')!.getAttribute('src')).toBe(
      'http://api.test/v1/images/400/s.webp'
    );
    expect(find('edit-step-0-picture-choose')!.textContent).toBe('Choose another picture');

    tap('edit-step-1-picture-remove');
    expect(find('edit-step-1-picture')).toBeNull();
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('edit-save');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    const sent = asked(fetchMock);
    // Nothing but the recipe is sent: a rewrite says which pictures stay.
    expect(sent).toHaveLength(2);
    expect((sent[1]!.body as { instructions: unknown }).instructions).toEqual([
      { text: 'Boil.', timer_minutes: 10, image_id: 'use-1' },
      { text: 'Serve.' },
    ]);
  });

  it('takes the picture off when asked to', async () => {
    await opened();
    tap('edit-picture-remove');
    expect(find('edit-picture')).toBeNull();
    fetchMock.mockResolvedValue(answer(204));
    tap('edit-save');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    const sent = asked(fetchMock);
    expect([sent[2]!.method, sent[2]!.url]).toEqual([
      'DELETE',
      'http://api.test/v1/recipes/r1/image',
    ]);
  });

  it('keeps the rows as they were typed when one is removed', async () => {
    await opened();
    type('edit-ingredient-1-name', 'pepper');
    tap('edit-ingredient-0-remove');
    // What was the second row is the first, with what was typed in it.
    expect(find('edit-ingredient-0-name')!.getAttribute('value')).toBe('salt');
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('edit-save');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    expect((asked(fetchMock)[1]!.body as { ingredients: unknown }).ingredients).toEqual([
      { name: 'pepper', unit: '', note: '' },
    ]);
  });

  it('says so when the recipe cannot be read, and reads it again when asked', async () => {
    fetchMock.mockResolvedValueOnce(answer(499));
    render(<App />);
    await waitFor(() => expect(find('edit-retry')).not.toBeNull());
    expect(find('edit-save')).toBeNull();
    fetchMock.mockResolvedValueOnce(answer(200, soup));
    tap('edit-retry');
    await waitFor(() => expect(find('edit-save')).not.toBeNull());
  });
});

describe('recipe form, opened from the form of a dish', () => {
  it('hands the recipe it wrote to that form, and goes back to it', async () => {
    lynx.__globalProps = { language: 'en-US', os: 'android', pageQuery: { for: 'asked-1' } };
    render(<App />);
    type('edit-recipe-title', 'Gravy');
    fetchMock.mockResolvedValueOnce(
      answer(201, { id: 'r9', title: 'Gravy', servings: 4, ingredients: [], instructions: [] })
    );
    tap('edit-save');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    // The recipe does not take the place of the form: the dish is under it.
    expect(open).not.toHaveBeenCalled();
    const handed = JSON.parse(kept.get('dish.lacking')!);
    expect(handed.asked).toBe('asked-1');
    expect(handed.recipe).toMatchObject({ id: 'r9', title: 'Gravy' });
    // What a list shows of it, and no more.
    expect(handed.recipe.ingredients).toBeUndefined();
    expect(kept.get('changed.recipes')).toBeTruthy();
  });
});
