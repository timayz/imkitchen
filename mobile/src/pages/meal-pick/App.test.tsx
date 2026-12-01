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
import { answer, asked, find, refusal, tap, type } from '../../test/screen.js';
import { waitingWrites } from '../../lib/waiting.js';
import { App } from './App.js';

function recipe(id: string, title: string) {
  return { id, title, prep_minutes: 0, cook_minutes: 0, servings: 2, created_at: 1, updated_at: 1 };
}
const soup = recipe('r1', 'Soup');
const bread = recipe('r2', 'Bread');
const supper = { id: 'p1', name: 'Supper', recipes: [bread, soup], created_at: 3, updated_at: 3 };
const settings = { list: { servings: 3, meals: 7, sources: 'plats_and_recipes' } };

const fetchMock = vi.fn<typeof fetch>();

/**
 * What the api is asked answers by its address: the dishes, the recipes,
 * the settings; a command is answered `written`.
 */
function api(plats: unknown, recipes: unknown, written: Response = answer(204)) {
  fetchMock.mockImplementation(async (url, init) => {
    const address = String(url);
    if ((init?.method ?? 'GET') !== 'GET') return written;
    if (address.includes('/v1/plats')) return answer(200, plats);
    if (address.includes('/v1/recipes')) return answer(200, recipes);
    return answer(200, settings);
  });
}

/** The commands the api was sent. */
function commands() {
  return asked(fetchMock).filter((one) => one.method !== 'GET');
}

function titles(id: string): (string | null)[] {
  const card = find(id);
  return card ? [...card.querySelectorAll('.body')].map((el) => el.textContent) : [];
}

function opened(queryItems: Record<string, string> = {}) {
  lynx.__globalProps = { language: 'en-US', theme: 'light', queryItems };
}

beforeEach(() => {
  open.mockReset();
  close.mockReset();
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  opened();
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe('picking a meal', () => {
  it('shows the dishes and the recipes of the user, for as many as their settings say', async () => {
    api({ plats: [supper] }, { recipes: [soup, bread] });
    const { container } = render(<App />);
    await waitFor(() => expect(find('pick-recipes')).not.toBeNull());
    await waitFor(() => expect(find('pick-servings')!.getAttribute('value')).toBe('3'));
    expect(find('pick-title')!.textContent).toBe('Add a meal');
    expect(find('pick-replaces')).toBeNull();
    expect(titles('pick-dishes')).toEqual(['Supper']);
    expect(titles('pick-recipes')).toEqual(['Soup', 'Bread']);
    expect(container.querySelector('.pick__made-of')!.textContent).toBe('Bread · Soup');
  });

  it('puts the recipe that is tapped on the list, and goes back to it', async () => {
    api({ plats: [supper] }, { recipes: [soup, bread] });
    render(<App />);
    await waitFor(() => expect(find('pick-recipe-r2')).not.toBeNull());
    await waitFor(() => expect(find('pick-servings')!.getAttribute('value')).toBe('3'));

    type('pick-servings', '6');
    tap('pick-recipe-r2');
    await waitFor(() => expect(close).toHaveBeenCalledTimes(1));
    expect(commands()).toMatchObject([
      {
        method: 'POST',
        url: 'http://api.test/v1/list/entries',
        body: { recipe_id: 'r2', servings: 6 },
      },
    ]);
    // The list reads again once it is back in front.
    expect(kept.get('changed.list')).toBeDefined();
  });

  it('puts a dish on the list as a dish, and only once', async () => {
    api({ plats: [supper] }, { recipes: [soup] });
    render(<App />);
    await waitFor(() => expect(find('pick-dish-p1')).not.toBeNull());
    await waitFor(() => expect(find('pick-servings')!.getAttribute('value')).toBe('3'));

    tap('pick-dish-p1');
    tap('pick-dish-p1');
    tap('pick-recipe-r1');
    await waitFor(() => expect(close).toHaveBeenCalledTimes(1));
    expect(commands().map((one) => one.body)).toEqual([{ plat_id: 'p1', servings: 3 }]);
  });

  it('leaves the servings to the api when none is typed', async () => {
    fetchMock.mockImplementation(async (url, init) => {
      const address = String(url);
      if ((init?.method ?? 'GET') !== 'GET') return answer(201, { id: 'e9', servings: 4 });
      if (address.includes('/v1/plats')) return answer(200, { plats: [] });
      if (address.includes('/v1/recipes')) return answer(200, { recipes: [soup] });
      return answer(499);
    });
    render(<App />);
    await waitFor(() => expect(find('pick-recipe-r1')).not.toBeNull());
    tap('pick-recipe-r1');
    await waitFor(() => expect(close).toHaveBeenCalledTimes(1));
    expect(commands().map((one) => one.body)).toEqual([{ recipe_id: 'r1' }]);
  });

  it('replaces the entry it was opened for, for as many as it was cooked for', async () => {
    opened({ entry: 'e1', servings: '5', title: 'Old stew' });
    api({ plats: [supper] }, { recipes: [soup] });
    render(<App />);
    await waitFor(() => expect(find('pick-recipe-r1')).not.toBeNull());
    expect(find('pick-title')!.textContent).toBe('Replace a meal');
    expect(find('pick-replaces')!.textContent).toBe('In place of Old stew.');
    expect(find('pick-servings')!.getAttribute('value')).toBe('5');
    // The settings are not asked: the meal it replaces says for how many.
    expect(asked(fetchMock).some((one) => one.url.endsWith('/v1/settings'))).toBe(false);

    tap('pick-recipe-r1');
    await waitFor(() => expect(close).toHaveBeenCalledTimes(1));
    expect(commands()).toMatchObject([
      {
        method: 'PUT',
        url: 'http://api.test/v1/list/entries/e1',
        body: { recipe_id: 'r1', servings: 5 },
      },
    ]);
  });

  it('says under the meal what the api refused of it, and stays', async () => {
    api(
      { plats: [supper] },
      { recipes: [soup] },
      refusal(422, 'validation_failed', 'Some of this is not right.', [
        { field: 'servings', code: 'range', message: 'Must be between 1 and 1000.' },
      ])
    );
    render(<App />);
    await waitFor(() => expect(find('pick-recipe-r1')).not.toBeNull());
    await waitFor(() => expect(find('pick-servings')!.getAttribute('value')).toBe('3'));
    type('pick-servings', '0');
    tap('pick-recipe-r1');
    await waitFor(() => expect(find('pick-recipe-r1-error')).not.toBeNull());
    expect(find('pick-recipe-r1-error')!.textContent).toBe('Must be between 1 and 1000.');
    expect(find('pick-dish-p1-error')).toBeNull();
    expect(close).not.toHaveBeenCalled();
    expect(kept.get('changed.list')).toBeUndefined();

    // Another one may be picked.
    api({ plats: [supper] }, { recipes: [soup] });
    type('pick-servings', '2');
    tap('pick-dish-p1');
    await waitFor(() => expect(close).toHaveBeenCalledTimes(1));
  });

  it('says a full list is full', async () => {
    api({ plats: [] }, { recipes: [soup] }, refusal(409, 'list_full', 'Your list is full.'));
    render(<App />);
    await waitFor(() => expect(find('pick-recipe-r1')).not.toBeNull());
    tap('pick-recipe-r1');
    await waitFor(() => expect(find('pick-recipe-r1-error')).not.toBeNull());
    expect(find('pick-recipe-r1-error')!.textContent).toBe('Your list is full.');
  });

  it('searches the dishes and the recipes for what is typed', async () => {
    api({ plats: [supper] }, { recipes: [soup, bread] });
    render(<App />);
    await waitFor(() => expect(find('pick-recipes')).not.toBeNull());

    vi.useFakeTimers();
    api({ plats: [] }, { recipes: [] });
    type('pick-search', 'p');
    type('pick-search', 'pie ');
    await vi.advanceTimersByTimeAsync(400);
    vi.useRealTimers();
    await waitFor(() => expect(find('pick-none')).not.toBeNull());
    const urls = asked(fetchMock).map((one) => one.url);
    expect(urls).toContain('http://api.test/v1/plats?q=pie');
    expect(urls).toContain('http://api.test/v1/recipes?q=pie');
    expect(urls.some((url) => url.endsWith('?q=p'))).toBe(false);
    expect(find('pick-none')!.textContent).toBe('Nothing is found.');
    expect(find('pick-nothing')).toBeNull();
  });

  it('reads the page that follows of the recipes when asked for more', async () => {
    api({ plats: [] }, { recipes: [soup], next: 'c1' });
    render(<App />);
    await waitFor(() => expect(find('pick-more-recipes')).not.toBeNull());
    expect(find('pick-dishes')).toBeNull();

    api({ plats: [] }, { recipes: [bread] });
    tap('pick-more-recipes');
    await waitFor(() => expect(titles('pick-recipes')).toEqual(['Soup', 'Bread']));
    expect(asked(fetchMock).map((one) => one.url)).toContain('http://api.test/v1/recipes?after=c1');
    expect(find('pick-more-recipes')).toBeNull();
  });

  it('says so when the user has nothing to pick', async () => {
    api({ plats: [] }, { recipes: [] });
    render(<App />);
    await waitFor(() => expect(find('pick-nothing')).not.toBeNull());
    expect(find('pick-search')).toBeNull();
    expect(find('pick-none')).toBeNull();
  });

  it('says what went wrong, and reads again when asked', async () => {
    fetchMock.mockResolvedValue(answer(499));
    render(<App />);
    await waitFor(() => expect(find('pick-unread')).not.toBeNull());

    api({ plats: [supper] }, { recipes: [soup] });
    tap('pick-retry');
    await waitFor(() => expect(find('pick-recipe-r1')).not.toBeNull());
    expect(find('pick-unread')).toBeNull();
  });

  it('picks among what the device keeps without a connection, for the api to be told later', async () => {
    kept.set('read.plats', JSON.stringify({ plats: [supper] }));
    kept.set('read.recipes', JSON.stringify({ recipes: [soup, bread] }));
    fetchMock.mockResolvedValue(answer(499));
    render(<App />);
    await waitFor(() => expect(find('pick-recipe-r2')).not.toBeNull());
    await waitFor(() => expect(titles('pick-dishes')).toEqual(['Supper']));
    expect(find('pick-unread')).toBeNull();

    tap('pick-recipe-r2');
    await waitFor(() => expect(close).toHaveBeenCalledTimes(1));
    expect((await waitingWrites()).map((one) => one.write)).toEqual([
      { kind: 'list.add', body: { recipe_id: 'r2' }, recipe: bread },
    ]);
    expect(kept.get('changed.list')).toBeDefined();
  });
});
