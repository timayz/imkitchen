import { render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { open, close, kept } = vi.hoisted(() => ({
  open: vi.fn(),
  close: vi.fn(),
  kept: new Map<string, string>(),
}));
vi.mock('sparkling-navigation', () => ({ open, close }));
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
import { answer, asked, comeBack, find, refusal, tap, type } from '../../test/screen.js';
import { App } from './App.js';

function recipe(id: string, title: string) {
  return { id, title, prep_minutes: 0, cook_minutes: 0, servings: 2, created_at: 1, updated_at: 1 };
}
const soup = recipe('r1', 'Soup');
const bread = recipe('r2', 'Bread');
const pie = recipe('r3', 'Pie');
const supper = { id: 'p1', name: 'Supper', recipes: [bread, soup], created_at: 3, updated_at: 3 };

const fetchMock = vi.fn<typeof fetch>();

/** What the api is asked answers by its address: the dish, the recipes. */
function api(recipes: unknown, plat: unknown = supper) {
  fetchMock.mockImplementation(async (url, init) => {
    const address = String(url);
    if ((init?.method ?? 'GET') !== 'GET') return answer(204);
    return address.includes('/v1/plats/') ? answer(200, plat) : answer(200, recipes);
  });
}

/** The titles of the recipes of the dish, in the order they are served. */
function chosen(): (string | null)[] {
  const card = find('compose-chosen');
  return card ? [...card.querySelectorAll('.compose__title')].map((el) => el.textContent) : [];
}

/** The titles of the recipes offered to be added. */
function others(): (string | null)[] {
  const card = find('compose-others');
  return card ? [...card.querySelectorAll('.compose__title')].map((el) => el.textContent) : [];
}

beforeEach(() => {
  open.mockReset();
  open.mockImplementation((_asked: unknown, done: (res: { code: number }) => void) =>
    done({ code: 1 })
  );
  close.mockReset();
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US', os: 'android' };
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe('dish form, a new dish', () => {
  it('composes the dish of the recipes picked, in the order set, and makes way for it', async () => {
    api({ recipes: [soup, bread, pie] });
    render(<App />);
    expect(find('compose-title')!.textContent).toBe('New dish');
    await waitFor(() => expect(others()).toEqual(['Soup', 'Bread', 'Pie']));
    expect(find('compose-chosen-none')!.textContent).toContain('No recipe yet');

    type('compose-name', 'Supper');
    tap('compose-add-r1');
    tap('compose-add-r3');
    tap('compose-add-r2');
    await waitFor(() => expect(chosen()).toEqual(['Soup', 'Pie', 'Bread']));
    // A recipe of the dish is no longer offered.
    expect(find('compose-others')).toBeNull();
    expect(find('compose-others-none')).not.toBeNull();

    tap('compose-chosen-2-up');
    await waitFor(() => expect(chosen()).toEqual(['Soup', 'Bread', 'Pie']));
    tap('compose-chosen-0-down');
    await waitFor(() => expect(chosen()).toEqual(['Bread', 'Soup', 'Pie']));
    // The first is not served earlier, nor the last one later.
    tap('compose-chosen-0-up');
    tap('compose-chosen-2-down');
    tap('compose-chosen-2-remove');
    await waitFor(() => expect(chosen()).toEqual(['Bread', 'Soup']));
    expect(others()).toEqual(['Pie']);

    fetchMock.mockResolvedValue(answer(201, supper));
    tap('compose-save');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    const sent = asked(fetchMock).at(-1)!;
    expect([sent.method, sent.url]).toEqual(['POST', 'http://api.test/v1/plats']);
    expect(sent.body).toEqual({ name: 'Supper', recipe_ids: ['r2', 'r1'] });
    const asking = open.mock.calls[0]![0];
    expect(asking.scheme).toContain('bundle=dish.lynx.bundle');
    expect(asking.scheme).toContain('id=p1');
    expect(asking.options.replace).toBe(true);
    // The list is told to read itself again.
    expect(kept.get('changed.plats')).toBeTruthy();
  });

  it('composes the dish once, however often it is asked', async () => {
    api({ recipes: [soup] });
    render(<App />);
    await waitFor(() => expect(find('compose-add-r1')).not.toBeNull());
    tap('compose-add-r1');
    await waitFor(() => expect(chosen()).toEqual(['Soup']));
    fetchMock.mockResolvedValue(answer(201, supper));
    tap('compose-save');
    tap('compose-save');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    expect(asked(fetchMock).filter((one) => one.method === 'POST')).toHaveLength(1);
  });

  it('says what the api refuses under what it refused', async () => {
    api({ recipes: [soup, bread] });
    render(<App />);
    await waitFor(() => expect(find('compose-add-r1')).not.toBeNull());
    fetchMock.mockResolvedValue(
      refusal(422, 'validation_failed', 'Some fields are not valid.', [
        { field: 'name', code: 'length', message: 'Must be 1 to 200 characters long.' },
        { field: 'recipe_ids', code: 'count', message: 'Choose 1 to 20 recipes.' },
      ])
    );
    tap('compose-save');
    await waitFor(() => expect(find('compose-error')).not.toBeNull());
    expect(find('compose-error')!.textContent).toBe('Some fields are not valid.');
    expect(find('compose-chosen-error')!.textContent).toBe('Choose 1 to 20 recipes.');
    expect(elementTree.root!.querySelector('.field__input--invalid')).not.toBeNull();
    expect(open).not.toHaveBeenCalled();

    // A recipe deleted meanwhile, on another device.
    tap('compose-add-r1');
    tap('compose-add-r2');
    await waitFor(() => expect(chosen()).toEqual(['Soup', 'Bread']));
    fetchMock.mockResolvedValue(
      refusal(422, 'validation_failed', 'Some fields are not valid.', [
        {
          field: 'recipe_ids[1]',
          code: 'recipe_not_found',
          message: 'This recipe does not exist.',
        },
      ])
    );
    tap('compose-save');
    await waitFor(() =>
      expect(find('compose-chosen')!.querySelector('.field__error')).not.toBeNull()
    );
    const rows = [...find('compose-chosen')!.querySelectorAll('.compose__row')];
    expect(rows[0]!.querySelector('.field__error')).toBeNull();
    expect(rows[1]!.querySelector('.field__error')!.textContent).toBe(
      'This recipe does not exist.'
    );
    // The form is still there to be sent again.
    fetchMock.mockResolvedValue(answer(201, supper));
    tap('compose-chosen-1-remove');
    tap('compose-save');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    expect(asked(fetchMock).at(-1)!.body).toEqual({ name: '', recipe_ids: ['r1'] });
  });

  it('searches the recipes to pick among, and reads more of them', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: [soup], next: 'c1' }));
    render(<App />);
    await waitFor(() => expect(find('compose-more')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(200, { recipes: [bread] }));
    tap('compose-more');
    await waitFor(() => expect(others()).toEqual(['Soup', 'Bread']));
    expect(asked(fetchMock)[1]!.url).toBe('http://api.test/v1/recipes?after=c1');
    expect(find('compose-more')).toBeNull();

    vi.useFakeTimers();
    fetchMock.mockResolvedValue(answer(200, { recipes: [pie] }));
    type('compose-search', 'pi');
    await vi.advanceTimersByTimeAsync(400);
    vi.useRealTimers();
    await waitFor(() => expect(others()).toEqual(['Pie']));
    expect(asked(fetchMock)[2]!.url).toBe('http://api.test/v1/recipes?q=pi');
  });

  it('says so when there is no recipe to compose a dish of', async () => {
    api({ recipes: [] });
    render(<App />);
    await waitFor(() =>
      expect(find('compose-chosen-none')!.textContent).toContain('You have no recipe yet')
    );
    expect(find('compose-search')).toBeNull();
  });

  it('says so when the recipes cannot be read, and reads them again when asked', async () => {
    fetchMock.mockResolvedValue(answer(499));
    render(<App />);
    await waitFor(() => expect(find('compose-recipes-error')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(200, { recipes: [soup] }));
    tap('compose-recipes-retry');
    await waitFor(() => expect(others()).toEqual(['Soup']));
    expect(find('compose-recipes-error')).toBeNull();
  });

  it('offers no more recipe once the dish is full', async () => {
    const many = Array.from({ length: 21 }, (_, index) => recipe(`m${index}`, `Recipe ${index}`));
    api({ recipes: many });
    render(<App />);
    await waitFor(() => expect(find('compose-add-m0')).not.toBeNull());
    for (let index = 0; index < 20; index += 1) {
      tap(`compose-add-m${index}`);
      await waitFor(() => expect(chosen()).toHaveLength(index + 1));
    }
    expect(find('compose-full')!.textContent).toBe('A dish holds 20 recipes at most.');
    expect(find('compose-others')).toBeNull();
  });
});

describe('dish form, a dish recomposed', () => {
  beforeEach(() => {
    lynx.__globalProps = { language: 'en-US', os: 'android', pageQuery: { id: 'p1' } };
  });

  it('starts from the dish as it stands, sends it as a whole and goes back to it', async () => {
    api({ recipes: [soup, bread, pie] });
    render(<App />);
    expect(find('compose-title')!.textContent).toBe('Edit the dish');
    await waitFor(() => expect(chosen()).toEqual(['Bread', 'Soup']));
    expect(find('compose-name')!.getAttribute('value')).toBe('Supper');
    await waitFor(() => expect(others()).toEqual(['Pie']));

    tap('compose-add-r3');
    tap('compose-chosen-0-remove');
    await waitFor(() => expect(chosen()).toEqual(['Soup', 'Pie']));
    tap('compose-save');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    const sent = asked(fetchMock).at(-1)!;
    expect([sent.method, sent.url]).toEqual(['PUT', 'http://api.test/v1/plats/p1']);
    expect(sent.body).toEqual({ name: 'Supper', recipe_ids: ['r1', 'r3'] });
    expect(open).not.toHaveBeenCalled();
    expect(kept.get('changed.plats')).toBeTruthy();
  });

  it('says so when the dish cannot be read, and reads it again when asked', async () => {
    fetchMock.mockResolvedValue(answer(499));
    render(<App />);
    await waitFor(() => expect(find('compose-retry')).not.toBeNull());
    expect(find('compose-name')).toBeNull();
    api({ recipes: [soup] });
    tap('compose-retry');
    await waitFor(() => expect(chosen()).toEqual(['Bread', 'Soup']));
    expect(find('compose-error')).toBeNull();
  });
});

describe('dish form, a recipe it lacks', () => {
  /** What the form asked the screen it just opened for. */
  const askedFor = (call: number) =>
    /[?&]for=([^&]+)/.exec(open.mock.calls[call]![0].scheme as string)![1]!;
  const gravy = recipe('r9', 'Gravy');

  it('is written on a screen of its own, and picked when the form is back, as it was left', async () => {
    api({ recipes: [soup, bread] });
    render(<App />);
    await waitFor(() => expect(find('compose-add-r1')).not.toBeNull());
    type('compose-name', 'Sunday roast');
    tap('compose-add-r1');

    tap('compose-write');
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=recipe-edit.lynx.bundle');
    // That screen wrote it, and left it for this form.
    kept.set('dish.lacking', JSON.stringify({ asked: askedFor(0), recipe: gravy }));
    comeBack();
    await waitFor(() => expect(chosen()).toEqual(['Soup', 'Gravy']));
    // Taken once.
    expect(kept.get('dish.lacking')).toBe('');

    tap('compose-save');
    await waitFor(() => expect(asked(fetchMock).some((one) => one.method === 'POST')).toBe(true));
    const sent = asked(fetchMock).find((one) => one.method === 'POST')!;
    expect(sent.body).toEqual({ name: 'Sunday roast', recipe_ids: ['r1', 'r9'] });
  });

  it('is imported the same way, and the form stays as it is when none was made', async () => {
    api({ recipes: [soup] });
    render(<App />);
    await waitFor(() => expect(find('compose-add-r1')).not.toBeNull());
    tap('compose-add-r1');

    tap('compose-import');
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=recipe-import.lynx.bundle');
    // Given up: nothing was left.
    comeBack();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(chosen()).toEqual(['Soup']);

    // What another form asked for is not this one's.
    kept.set('dish.lacking', JSON.stringify({ asked: 'another', recipe: gravy }));
    comeBack();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(chosen()).toEqual(['Soup']);
    expect(kept.get('dish.lacking')).not.toBe('');
  });

  it('is offered with no recipe at all, and not once the dish is full', async () => {
    api({ recipes: [] });
    const first = render(<App />);
    await waitFor(() => expect(find('compose-chosen-none')).not.toBeNull());
    expect(find('compose-write')).not.toBeNull();
    expect(find('compose-import')).not.toBeNull();
    first.unmount();

    const many = Array.from({ length: 20 }, (_, index) => recipe(`m${index}`, `Recipe ${index}`));
    api({ recipes: [] }, { ...supper, recipes: many });
    lynx.__globalProps = { language: 'en-US', os: 'android', pageQuery: { id: 'p1' } };
    render(<App />);
    await waitFor(() => expect(find('compose-full')).not.toBeNull());
    expect(find('compose-lacking')).toBeNull();
  });
});
