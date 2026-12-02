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

import { forgetSessionInMemory } from '../../lib/session.js';
import { answer, asked, find, tap } from '../../test/screen.js';
import { Library } from './Library.js';

const recipe = (id: string, title: string) => ({
  id,
  title,
  prep_minutes: 5,
  cook_minutes: 0,
  servings: 2,
  created_at: 1,
  updated_at: 1,
});
const soup = recipe('r1', 'Soup');
const bread = recipe('r2', 'Bread');
const supper = { id: 'p1', name: 'Supper', recipes: [bread], created_at: 3, updated_at: 3 };

const fetchMock = vi.fn<typeof fetch>();

/** What the api answers each thing it is asked, by its address. */
function api(answers: Record<string, unknown>) {
  fetchMock.mockImplementation(async (url, init) => {
    const key = `${init?.method ?? 'GET'} ${String(url).replace('http://api.test/v1', '')}`;
    return key in answers ? answer(200, answers[key]) : answer(404);
  });
}

beforeEach(() => {
  open.mockReset();
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US', theme: 'light' };
});

afterEach(() => vi.unstubAllGlobals());

describe('library', () => {
  it('opens on the dishes, with the recipes that are in none above them', async () => {
    api({
      'GET /plats': { plats: [supper] },
      'GET /recipes?in_plat=false': { recipes: [soup] },
    });
    render(<Library />);
    await waitFor(() => expect(find('dishes-apart-r1')).not.toBeNull());
    expect(find('dish-p1')).not.toBeNull();
    // Every recipe is not read until it is asked for.
    expect(find('library-recipes')).toBeNull();
    expect(asked(fetchMock).map((one) => one.url)).toEqual([
      'http://api.test/v1/plats',
      'http://api.test/v1/recipes?in_plat=false',
    ]);
  });

  it('shows every recipe in place of the dishes, and keeps both as they were left', async () => {
    api({
      'GET /plats': { plats: [supper] },
      'GET /recipes?in_plat=false': { recipes: [] },
      'GET /recipes': { recipes: [soup, bread] },
    });
    render(<Library />);
    await waitFor(() => expect(find('dish-p1')).not.toBeNull());

    tap('dishes-show-recipes');
    await waitFor(() => expect(find('recipe-r2')).not.toBeNull());
    expect(find('library-dishes')!.getAttribute('class')).toContain('shell__tab--away');
    expect(find('library-recipes')!.getAttribute('class')).not.toContain('shell__tab--away');
    // The dishes are still there, as they were read.
    expect(find('dish-p1')).not.toBeNull();

    const read = fetchMock.mock.calls.length;
    tap('recipes-show-dishes');
    expect(find('library-recipes')!.getAttribute('class')).toContain('shell__tab--away');
    expect(find('recipe-r2')).not.toBeNull();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(fetchMock.mock.calls.length).toBe(read);
  });

  it('adds a dish, a recipe or an import from one button', async () => {
    api({ 'GET /plats': { plats: [] }, 'GET /recipes?in_plat=false': { recipes: [] } });
    render(<Library />);
    await waitFor(() => expect(find('dishes-none')).not.toBeNull());
    expect(find('dishes-add-card')).toBeNull();

    for (const what of ['dish', 'recipe', 'import']) {
      tap('dishes-add');
      tap(`dishes-add-${what}`);
      // What was asked is on its way: the choice is closed.
      expect(find('dishes-add-card')).toBeNull();
    }
    tap('dishes-add');
    tap('dishes-add-cancel');
    expect(find('dishes-add-card')).toBeNull();
    const schemes = open.mock.calls.map(([call]) => call.scheme as string);
    expect(schemes).toHaveLength(3);
    expect(schemes[0]).toContain('bundle=dish-edit.lynx.bundle');
    expect(schemes[1]).toContain('bundle=recipe-edit.lynx.bundle');
    expect(schemes[2]).toContain('bundle=recipe-import.lynx.bundle');
  });

  it('lists the dish made of a recipe that was in none at once', async () => {
    api({
      'GET /plats': { plats: [supper] },
      'GET /recipes?in_plat=false': { recipes: [soup] },
      'POST /plats': { id: 'p9', name: 'Soup', recipes: [soup], created_at: 9, updated_at: 9 },
    });
    render(<Library />);
    await waitFor(() => expect(find('dishes-apart-make-r1')).not.toBeNull());
    tap('dishes-apart-make-r1');
    await waitFor(() => expect(find('dish-p9')).not.toBeNull());
    expect(find('dish-p1')).not.toBeNull();
    expect(find('dishes-apart')).toBeNull();
  });
});
