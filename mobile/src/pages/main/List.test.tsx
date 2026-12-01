import { render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { open, kept } = vi.hoisted(() => ({ open: vi.fn(), kept: new Map<string, string>() }));
vi.mock('sparkling-navigation', () => ({ open, close: vi.fn() }));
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

import { noteChange } from '../../lib/changes.js';
import { forgetSessionInMemory } from '../../lib/session.js';
import { answer, asked, find, refusal, tap, type } from '../../test/screen.js';
import { List } from './List.js';

const bread = {
  id: 'r2',
  title: 'Bread',
  prep_minutes: 0,
  cook_minutes: 0,
  servings: 1,
  created_at: 1,
  updated_at: 1,
};
const soup = {
  id: 'r1',
  title: 'Soup',
  prep_minutes: 5,
  cook_minutes: 20,
  servings: 2,
  image: {
    small: { url: '/v1/images/400/a.webp', width: 400, height: 300 },
    large: { url: '/v1/images/1200/a.webp', width: 1200, height: 900 },
  },
  created_at: 2,
  updated_at: 2,
};
const supper = { id: 'p1', name: 'Supper', recipes: [bread, soup], created_at: 3, updated_at: 3 };

const monday = { id: 'e1', servings: 4, plat: supper };
const tuesday = { id: 'e2', servings: 1, recipe: bread };

const settings = { servings: 4, meals: 7, sources: 'plats_and_recipes' };

const fetchMock = vi.fn<typeof fetch>();

/** The container is back in front. */
function show() {
  lynx.getJSModule('GlobalEventEmitter').emit('onShow', []);
}

function texts(container: Element, selector: string): (string | null)[] {
  return [...container.querySelectorAll(selector)].map((el) => el.textContent);
}

beforeEach(() => {
  open.mockReset();
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US', theme: 'light' };
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('list', () => {
  it('shows the meals of the user, each as its recipe or its dish now stands', async () => {
    fetchMock.mockResolvedValue(answer(200, { entries: [monday, tuesday] }));
    const { container } = render(<List />);
    await waitFor(() => expect(find('meal-e1')).not.toBeNull());
    expect(asked(fetchMock).map((one) => one.url)).toEqual(['http://api.test/v1/list']);
    expect(texts(container, '.pcard__title')).toEqual(['Supper', 'Bread']);
    expect(texts(container, '.meal__made-of')).toEqual(['Bread · Soup']);
    expect(texts(container, '.meal__serves')).toEqual(['Serves 4', 'Serves 1']);
    // A dish shows the picture of the first of its recipes that has one.
    const images = [...container.querySelectorAll('image')].map((el) => el.getAttribute('src'));
    expect(images).toEqual(['http://api.test/v1/images/400/a.webp']);
    expect(find('list-count')!.textContent).toBe('2 meals');
    expect(find('list-none')).toBeNull();
  });

  it('says so when the list is empty', async () => {
    fetchMock.mockResolvedValue(answer(200, { entries: [] }));
    render(<List />);
    await waitFor(() => expect(find('list-none')).not.toBeNull());
    expect(find('list-none')!.textContent).toContain('Your list is empty');
    expect(find('list-count')).toBeNull();
  });

  it('asks before it generates over a list that holds meals, and says what is replaced', async () => {
    fetchMock.mockResolvedValueOnce(answer(200, { entries: [tuesday] }));
    const { container } = render(<List />);
    await waitFor(() => expect(find('meal-e2')).not.toBeNull());

    // The first tap replaces nothing: it asks how many, as the settings say.
    fetchMock.mockResolvedValueOnce(answer(200, { list: settings }));
    tap('list-generate');
    await waitFor(() => expect(find('list-generate-meals')!.getAttribute('value')).toBe('7'));
    expect(find('list-generate-servings')!.getAttribute('value')).toBe('4');
    expect(asked(fetchMock).map((one) => `${one.method} ${one.url}`)).toEqual([
      'GET http://api.test/v1/list',
      'GET http://api.test/v1/settings',
    ]);
    expect(find('list-generate-replaces')!.textContent).toContain('Your list holds 1 meal');
    expect(find('list-generate-confirm')!.textContent).toBe('Replace my list');
    expect(texts(container, '.pcard__title')).toEqual(['Bread']);

    // Cancelled, the list is as it was.
    tap('list-generate-cancel');
    expect(find('list-generate-card')).toBeNull();
    expect(fetchMock).toHaveBeenCalledTimes(2);

    // Confirmed, for the numbers typed, this once.
    fetchMock.mockResolvedValueOnce(answer(200, { list: settings }));
    tap('list-generate');
    await waitFor(() => expect(find('list-generate-meals')!.getAttribute('value')).toBe('7'));
    type('list-generate-meals', '3');
    type('list-generate-servings', '2');
    fetchMock.mockResolvedValueOnce(answer(201, { entries: [monday] }));
    tap('list-generate-confirm');
    await waitFor(() => expect(find('list-done')).not.toBeNull());
    const sent = asked(fetchMock)[3]!;
    expect(sent.method).toBe('POST');
    expect(sent.url).toBe('http://api.test/v1/list/generate');
    expect(sent.body).toEqual({ meals: 3, servings: 2 });
    expect(find('list-done')!.textContent).toBe('Your list is generated.');
    expect(find('list-generate-card')).toBeNull();
    expect(texts(container, '.pcard__title')).toEqual(['Supper']);
    expect(find('list-count')!.textContent).toBe('1 meal');
    expect(fetchMock).toHaveBeenCalledTimes(4);
  });

  it('generates an empty list with nothing to warn of, as the settings say when they cannot be read', async () => {
    fetchMock.mockResolvedValueOnce(answer(200, { entries: [] }));
    render(<List />);
    await waitFor(() => expect(find('list-none')).not.toBeNull());

    fetchMock.mockRejectedValueOnce(new Error('unreachable'));
    tap('list-generate');
    await waitFor(() => expect(find('list-generate-card')).not.toBeNull());
    expect(find('list-generate-replaces')).toBeNull();
    expect(find('list-generate-confirm')!.textContent).toBe('Generate my list');

    fetchMock.mockResolvedValueOnce(answer(201, { entries: [monday] }));
    tap('list-generate-confirm');
    await waitFor(() => expect(find('meal-e1')).not.toBeNull());
    // Nothing typed: the api goes by the settings.
    expect(asked(fetchMock)[2]!.body).toEqual({});
  });

  it('says what the api refused of generating, and leaves the list as it is', async () => {
    fetchMock.mockResolvedValueOnce(answer(200, { entries: [] }));
    render(<List />);
    await waitFor(() => expect(find('list-none')).not.toBeNull());

    fetchMock.mockResolvedValueOnce(answer(200, { list: settings }));
    tap('list-generate');
    await waitFor(() => expect(find('list-generate-card')).not.toBeNull());
    fetchMock.mockResolvedValueOnce(
      refusal(409, 'nothing_to_generate', 'You have nothing to generate a list from.')
    );
    tap('list-generate-confirm');
    await waitFor(() => expect(find('list-error')).not.toBeNull());
    expect(find('list-error')!.textContent).toBe('You have nothing to generate a list from.');
    expect(find('list-done')).toBeNull();
    expect(find('list-none')).not.toBeNull();

    // A number it refuses is said under its field.
    fetchMock.mockResolvedValueOnce(
      refusal(422, 'validation_failed', 'Some fields are not valid.', [
        { field: 'meals', code: 'range', message: 'This must be between 1 and 31.' },
      ])
    );
    tap('list-generate-confirm');
    await waitFor(() =>
      expect(find('list-generate-card')!.textContent).toContain('This must be between 1 and 31.')
    );
  });

  it('takes a meal off the list', async () => {
    fetchMock.mockResolvedValueOnce(answer(200, { entries: [monday, tuesday] }));
    render(<List />);
    await waitFor(() => expect(find('meal-e1')).not.toBeNull());

    fetchMock.mockResolvedValueOnce(answer(204));
    tap('meal-e1-remove');
    await waitFor(() => expect(find('meal-e1')).toBeNull());
    const sent = asked(fetchMock)[1]!;
    expect(sent.method).toBe('DELETE');
    expect(sent.url).toBe('http://api.test/v1/list/entries/e1');
    expect(find('meal-e2')).not.toBeNull();
    expect(find('list-done')!.textContent).toBe('The meal is off your list.');
  });

  it('says under a meal what the api refused of taking it off', async () => {
    fetchMock.mockResolvedValueOnce(answer(200, { entries: [monday, tuesday] }));
    render(<List />);
    await waitFor(() => expect(find('meal-e2')).not.toBeNull());

    fetchMock.mockResolvedValueOnce(answer(499));
    tap('meal-e2-remove');
    await waitFor(() => expect(find('meal-e2-error')).not.toBeNull());
    expect(find('meal-e2')).not.toBeNull();
    expect(find('meal-e1-error')).toBeNull();
    expect(find('list-error')).toBeNull();
  });

  it('opens a meal, and the screen a meal is picked on', async () => {
    fetchMock.mockResolvedValue(answer(200, { entries: [monday, tuesday] }));
    render(<List />);
    await waitFor(() => expect(find('meal-e1')).not.toBeNull());
    tap('meal-e1-open');
    tap('meal-e2-open');
    tap('list-add');
    tap('meal-e1-replace');
    const schemes = open.mock.calls.map(([sent]) => sent.scheme as string);
    expect(schemes[0]).toContain('bundle=dish.lynx.bundle');
    expect(schemes[0]).toContain('id=p1');
    expect(schemes[1]).toContain('bundle=recipe.lynx.bundle');
    expect(schemes[1]).toContain('id=r2');
    expect(schemes[2]).toContain('bundle=meal-pick.lynx.bundle');
    expect(schemes[2]).not.toContain('entry=');
    expect(schemes[3]).toContain('bundle=meal-pick.lynx.bundle');
    expect(schemes[3]).toContain('entry=e1');
    expect(schemes[3]).toContain('servings=4');
    expect(schemes[3]).toContain('title=Supper');
  });

  it('reads the list again once another screen picked a meal, and not otherwise', async () => {
    fetchMock.mockResolvedValue(answer(200, { entries: [] }));
    render(<List />);
    await waitFor(() => expect(find('list-none')).not.toBeNull());

    show();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(fetchMock).toHaveBeenCalledTimes(1);

    fetchMock.mockResolvedValue(answer(200, { entries: [tuesday] }));
    await noteChange('list');
    show();
    await waitFor(() => expect(find('meal-e2')).not.toBeNull());

    // A recipe that was deleted left the list.
    fetchMock.mockResolvedValue(answer(200, { entries: [] }));
    await new Promise((resolve) => setTimeout(resolve, 2));
    await noteChange('recipes');
    show();
    await waitFor(() => expect(find('meal-e2')).toBeNull());
  });

  it('says what went wrong, and reads again when asked', async () => {
    fetchMock.mockResolvedValue(answer(499));
    render(<List />);
    await waitFor(() => expect(find('list-unread')).not.toBeNull());
    expect(find('list-none')).toBeNull();

    fetchMock.mockResolvedValue(answer(200, { entries: [monday] }));
    tap('list-retry');
    await waitFor(() => expect(find('meal-e1')).not.toBeNull());
    expect(find('list-unread')).toBeNull();
  });

  it('cooks a recipe of the list, and asks a dish which of its recipes', async () => {
    const lunch = { id: 'p2', name: 'Lunch', recipes: [soup], created_at: 4, updated_at: 4 };
    const wednesday = { id: 'e3', servings: 2, plat: lunch };
    fetchMock.mockResolvedValue(answer(200, { entries: [monday, tuesday, wednesday] }));
    render(<List />);
    await waitFor(() => expect(find('meal-e1')).not.toBeNull());
    const opened = () => open.mock.calls.map(([asked]) => asked.scheme as string);

    tap('meal-e2-cook');
    expect(opened()).toHaveLength(1);
    expect(opened()[0]).toContain('bundle=cook.lynx.bundle');
    expect(opened()[0]).toContain('id=r2');

    // A dish of several recipes: which one is asked under it.
    tap('meal-e1-cook');
    expect(opened()).toHaveLength(1);
    const asked = [...find('meal-e1-recipes')!.querySelectorAll('.body')];
    expect(asked.map((one) => one.textContent)).toEqual(['Bread', 'Soup']);
    tap('meal-e1-cook-r1');
    expect(opened()[1]).toContain('bundle=cook.lynx.bundle');
    expect(opened()[1]).toContain('id=r1');
    tap('meal-e1-cook');
    expect(find('meal-e1-recipes')).toBeNull();

    // A dish of one recipe has nothing to ask.
    tap('meal-e3-cook');
    expect(find('meal-e3-recipes')).toBeNull();
    expect(opened()[2]).toContain('id=r1');
  });
});
