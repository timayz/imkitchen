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
import { answer, comeBack, find, scrollToEnd, tap, type } from '../../test/screen.js';
import { Recipes } from './Recipes.js';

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
const bread = {
  id: 'r2',
  title: 'Bread',
  prep_minutes: 0,
  cook_minutes: 0,
  servings: 1,
  created_at: 1,
  updated_at: 1,
};

const fetchMock = vi.fn<typeof fetch>();

function urls(): string[] {
  return fetchMock.mock.calls.map(([url]) => String(url));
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
  vi.useRealTimers();
});

describe('recipes', () => {
  it('lists the recipes of the user, each with its time and its picture', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: [soup, bread] }));
    const { container } = render(<Recipes />);
    await waitFor(() => expect(find('recipe-r1')).not.toBeNull());
    expect(urls()).toEqual(['http://api.test/v1/recipes']);
    const metas = [...container.querySelectorAll('.rcard__meta')].map((el) => el.textContent);
    expect(metas).toEqual(['25 min · Serves 2', 'Serves 1']);
    const images = [...container.querySelectorAll('image')].map((el) => el.getAttribute('src'));
    expect(images).toEqual(['http://api.test/v1/images/400/a.webp']);
    expect(find('recipes-none')).toBeNull();
    expect(find('recipes-more')).toBeNull();
  });

  it('says so when there is none yet', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: [] }));
    render(<Recipes />);
    await waitFor(() => expect(find('recipes-none')).not.toBeNull());
    expect(find('recipes-none')!.textContent).toContain('You have no recipe yet');
  });

  it('reads the page that follows when asked for more', async () => {
    fetchMock.mockResolvedValueOnce(answer(200, { recipes: [soup], next: 'c1' }));
    render(<Recipes />);
    await waitFor(() => expect(find('recipes-more')).not.toBeNull());

    fetchMock.mockResolvedValueOnce(answer(200, { recipes: [bread] }));
    tap('recipes-more');
    await waitFor(() => expect(find('recipe-r2')).not.toBeNull());
    expect(urls()[1]).toBe('http://api.test/v1/recipes?after=c1');
    expect(find('recipe-r1')).not.toBeNull();
    expect(find('recipes-more')).toBeNull();
  });

  it('reads the page that follows as the end of the list is scrolled to, once', async () => {
    fetchMock.mockResolvedValueOnce(answer(200, { recipes: [soup], next: 'c1' }));
    render(<Recipes />);
    await waitFor(() => expect(find('recipes-more')).not.toBeNull());

    fetchMock.mockResolvedValueOnce(answer(200, { recipes: [bread] }));
    scrollToEnd('recipes-list');
    scrollToEnd('recipes-list');
    await waitFor(() => expect(find('recipe-r2')).not.toBeNull());
    expect(urls()).toEqual(['http://api.test/v1/recipes', 'http://api.test/v1/recipes?after=c1']);

    // There is no page after the last.
    scrollToEnd('recipes-list');
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it('searches what is typed, once it is typed', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: [soup, bread] }));
    render(<Recipes />);
    await waitFor(() => expect(find('recipe-r2')).not.toBeNull());

    vi.useFakeTimers();
    fetchMock.mockResolvedValue(answer(200, { recipes: [] }));
    type('recipes-search', 'cr');
    type('recipes-search', 'crème ');
    await vi.advanceTimersByTimeAsync(400);
    vi.useRealTimers();
    await waitFor(() => expect(find('recipes-none')).not.toBeNull());
    expect(urls()).toEqual([
      'http://api.test/v1/recipes',
      'http://api.test/v1/recipes?q=cr%C3%A8me',
    ]);
    expect(find('recipes-none')!.textContent).toBe(
      'Nothing matches “crème” in the titles or the ingredients of your recipes.'
    );
  });

  it('says what went wrong, and reads again when asked', async () => {
    fetchMock.mockResolvedValue(answer(499));
    render(<Recipes />);
    await waitFor(() => expect(find('recipes-error')).not.toBeNull());

    fetchMock.mockResolvedValue(answer(200, { recipes: [soup] }));
    tap('recipes-retry');
    await waitFor(() => expect(find('recipe-r1')).not.toBeNull());
    expect(find('recipes-error')).toBeNull();
  });

  it('opens a recipe, the form and the import on screens of their own', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: [soup] }));
    render(<Recipes />);
    await waitFor(() => expect(find('recipe-r1')).not.toBeNull());
    tap('recipe-r1');
    tap('recipes-new');
    tap('recipes-import');
    const schemes = open.mock.calls.map(([asked]) => asked.scheme as string);
    expect(schemes[0]).toContain('bundle=recipe.lynx.bundle');
    expect(schemes[0]).toContain('id=r1');
    expect(schemes[1]).toContain('bundle=recipe-edit.lynx.bundle');
    expect(schemes[1]).not.toContain('id=');
    expect(schemes[2]).toContain('bundle=recipe-import.lynx.bundle');
  });

  it('reads the list again once another screen wrote a recipe, and not otherwise', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: [] }));
    render(<Recipes />);
    await waitFor(() => expect(find('recipes-none')).not.toBeNull());

    comeBack();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(fetchMock).toHaveBeenCalledTimes(1);

    // Written a while ago: the list of the api has followed.
    fetchMock.mockResolvedValue(answer(200, { recipes: [soup] }));
    kept.set('changed.recipes', String(Date.now() - 5000));
    comeBack();
    await waitFor(() => expect(find('recipe-r1')).not.toBeNull());
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it('waits for the list of the api to have followed a recipe just written, and reads it once', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: [] }));
    render(<Recipes />);
    await waitFor(() => expect(find('recipes-none')).not.toBeNull());

    fetchMock.mockResolvedValue(answer(200, { recipes: [soup] }));
    await noteChange('recipes');
    comeBack();
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(fetchMock).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(find('recipe-r1')).not.toBeNull(), { timeout: 3000 });
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it('asks nothing while another tab is shown, and reads again when it comes back changed', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: [] }));
    const { rerender } = render(<Recipes active={true} />);
    await waitFor(() => expect(find('recipes-none')).not.toBeNull());

    rerender(<Recipes active={false} />);
    kept.set('changed.recipes', String(Date.now() - 5000));
    comeBack();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(fetchMock).toHaveBeenCalledTimes(1);

    fetchMock.mockResolvedValue(answer(200, { recipes: [soup] }));
    rerender(<Recipes active={true} />);
    await waitFor(() => expect(find('recipe-r1')).not.toBeNull());
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it('reads again what was read long ago, and leaves the pages read since when nothing changed', async () => {
    fetchMock.mockResolvedValueOnce(answer(200, { recipes: [soup], next: 'c1' }));
    render(<Recipes />);
    await waitFor(() => expect(find('recipes-more')).not.toBeNull());
    fetchMock.mockResolvedValueOnce(answer(200, { recipes: [bread] }));
    tap('recipes-more');
    await waitFor(() => expect(find('recipe-r2')).not.toBeNull());

    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(Date.now() + 120_000);
    fetchMock.mockResolvedValueOnce(answer(200, { recipes: [soup], next: 'c1' }));
    comeBack();
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(3));
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(find('recipe-r2')).not.toBeNull();

    // Written on another device meanwhile.
    vi.setSystemTime(Date.now() + 120_000);
    fetchMock.mockResolvedValueOnce(answer(200, { recipes: [bread] }));
    comeBack();
    await waitFor(() => expect(find('recipe-r1')).toBeNull());
    expect(find('recipe-r2')).not.toBeNull();
  });

  it('lists the recipes the device has read while the api cannot be reached', async () => {
    kept.set('recipes.kept', JSON.stringify(['r2', 'r1']));
    kept.set('recipe.r1', JSON.stringify({ ...soup, ingredients: [], instructions: [] }));
    kept.set('recipe.r2', JSON.stringify({ ...bread, ingredients: [], instructions: [] }));
    fetchMock.mockResolvedValue(answer(499));
    const { container } = render(<Recipes />);
    await waitFor(() => expect(find('recipes-kept')).not.toBeNull());
    expect(find('recipes-error')).not.toBeNull();
    const titles = () =>
      [...container.querySelectorAll('.pcard__title')].map((el) => el.textContent);
    expect(titles()).toEqual(['Bread', 'Soup']);
    tap('recipe-r1');
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=recipe.lynx.bundle');

    // The api answers again: its list, and nothing else.
    fetchMock.mockResolvedValue(answer(200, { recipes: [soup] }));
    tap('recipes-retry');
    await waitFor(() => expect(find('recipes-kept')).toBeNull());
    expect(titles()).toEqual(['Soup']);
  });

  it('shows the recipes as they were last listed while the api cannot be reached', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: [soup, bread] }));
    const first = render(<Recipes />);
    await waitFor(() => expect(kept.get('read.recipes')).toBeTruthy());
    first.unmount();

    fetchMock.mockResolvedValue(answer(499));
    render(<Recipes />);
    await waitFor(() => expect(find('recipes-offline')).not.toBeNull());
    expect(find('recipe-r1')).not.toBeNull();
    expect(find('recipe-r2')).not.toBeNull();
    expect(find('recipes-error')).toBeNull();
    expect(find('recipes-kept')).toBeNull();
  });
});
