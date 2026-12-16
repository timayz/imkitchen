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
import { answer, asked, find, refusal, tap } from '../../test/screen.js';
import { Apart } from './Apart.js';

const recipes = ['Soup', 'Bread', 'Tart', 'Stew', 'Jam'].map((title, index) => ({
  id: `r${index + 1}`,
  title,
  prep_minutes: 5,
  cook_minutes: 0,
  servings: 2,
  created_at: 1,
  updated_at: 1,
}));

const fetchMock = vi.fn<typeof fetch>();
const onMade = vi.fn();
const onAll = vi.fn();

function apart(q = '', turn = 0) {
  return <Apart q={q} turn={turn} onMade={onMade} onAll={onAll} />;
}

beforeEach(() => {
  open.mockReset();
  onMade.mockReset();
  onAll.mockReset();
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US', theme: 'light' };
});

afterEach(() => vi.unstubAllGlobals());

describe('recipes in no dish', () => {
  it('shows a few of them, the others once asked for, and leads to all the recipes', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes, next: 'c1' }));
    render(apart());
    await waitFor(() => expect(find('dishes-apart-r1')).not.toBeNull());
    expect(asked(fetchMock)[0]!.url).toBe('http://api.test/v1/recipes?in_plat=false');
    expect(find('dishes-apart-r3')).not.toBeNull();
    expect(find('dishes-apart-r4')).toBeNull();
    expect(find('dishes-apart-all')).toBeNull();
    expect(find('dishes-apart-more')!.textContent).toBe('2 more');

    tap('dishes-apart-more');
    expect(find('dishes-apart-r5')).not.toBeNull();
    expect(find('dishes-apart-more')).toBeNull();
    // There are more than the api said at once: they are among all the recipes.
    tap('dishes-apart-all');
    expect(onAll).toHaveBeenCalledOnce();

    tap('dishes-apart-r2');
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=recipe.lynx.bundle');
    expect(open.mock.calls[0]![0].scheme).toContain('id=r2');
  });

  it('shows nothing when every recipe is in a dish, or while the api cannot be reached', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: [] }));
    const first = render(apart());
    await waitFor(() => expect(fetchMock).toHaveBeenCalledOnce());
    expect(find('dishes-apart')).toBeNull();
    first.unmount();

    fetchMock.mockResolvedValue(answer(499));
    render(apart());
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(2));
    expect(find('dishes-apart')).toBeNull();
  });

  it('reads them again with the dishes, searched as they are', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: recipes.slice(0, 2) }));
    const { rerender } = render(apart());
    await waitFor(() => expect(find('dishes-apart-r2')).not.toBeNull());

    fetchMock.mockResolvedValue(answer(200, { recipes: recipes.slice(0, 1) }));
    rerender(apart('so', 1));
    await waitFor(() => expect(find('dishes-apart-r2')).toBeNull());
    expect(asked(fetchMock).at(-1)!.url).toBe('http://api.test/v1/recipes?q=so&in_plat=false');
    expect(find('dishes-apart-r1')).not.toBeNull();
  });

  it('makes a dish of one in one tap, once, and no longer shows it', async () => {
    fetchMock.mockResolvedValue(answer(200, { recipes: recipes.slice(0, 2) }));
    render(apart());
    await waitFor(() => expect(find('dishes-apart-make-r1')).not.toBeNull());

    // What the api refuses is said, and the recipe stays.
    fetchMock.mockResolvedValue(refusal(503, 'writes_paused', 'Try again in a moment.'));
    tap('dishes-apart-make-r1');
    await waitFor(() => expect(find('dishes-apart-error')).not.toBeNull());
    expect(find('dishes-apart-error')!.textContent).toBe('Try again in a moment.');
    expect(onMade).not.toHaveBeenCalled();
    expect(kept.has('changed.plats')).toBe(false);

    let made: (response: Response) => void = () => {};
    fetchMock.mockReset();
    fetchMock.mockReturnValue(new Promise((resolve) => (made = resolve)));
    tap('dishes-apart-make-r1');
    tap('dishes-apart-make-r1');
    tap('dishes-apart-make-r2');
    const plat = { id: 'p1', name: 'Soup', recipes: [recipes[0]], created_at: 2, updated_at: 2 };
    made(answer(201, plat));
    await waitFor(() => expect(onMade).toHaveBeenCalledOnce());
    const sent = asked(fetchMock);
    expect(sent).toHaveLength(1);
    expect(`${sent[0]!.method} ${sent[0]!.url}`).toBe('POST http://api.test/v1/plats');
    expect(sent[0]!.body).toEqual({ name: 'Soup', recipe_ids: ['r1'] });
    expect(onMade).toHaveBeenCalledWith(plat);
    await waitFor(() => expect(find('dishes-apart-r1')).toBeNull());
    expect(find('dishes-apart-r2')).not.toBeNull();
    expect(find('dishes-apart-error')).toBeNull();
    // The other screens are told to read the dishes again.
    expect(kept.has('changed.plats')).toBe(true);
  });
});
