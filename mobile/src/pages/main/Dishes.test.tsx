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
import { answer, find, tap, type } from '../../test/screen.js';
import { say } from '../../lib/writes.js';
import { Dishes } from './Dishes.js';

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
const snack = { id: 'p2', name: 'Snack', recipes: [bread], created_at: 2, updated_at: 2 };
const bare = { id: 'p3', name: 'Bare', recipes: [], created_at: 1, updated_at: 1 };

const fetchMock = vi.fn<typeof fetch>();

function urls(): string[] {
  return fetchMock.mock.calls.map(([url]) => String(url));
}

/** The container is back in front. */
function show() {
  lynx.getJSModule('GlobalEventEmitter').emit('onShow', []);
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

describe('dishes', () => {
  it('lists the dishes of the user, each with how many recipes it is made of', async () => {
    fetchMock.mockResolvedValue(answer(200, { plats: [supper, snack, bare] }));
    const { container } = render(<Dishes />);
    await waitFor(() => expect(find('dish-p1')).not.toBeNull());
    expect(urls()).toEqual(['http://api.test/v1/plats']);
    const metas = [...container.querySelectorAll('.rcard__meta')].map((el) => el.textContent);
    expect(metas).toEqual(['2 recipes', '1 recipe', 'No recipe']);
    // The picture of the first of its recipes that has one.
    const images = [...container.querySelectorAll('image')].map((el) => el.getAttribute('src'));
    expect(images).toEqual(['http://api.test/v1/images/400/a.webp']);
    expect(find('dishes-none')).toBeNull();
    expect(find('dishes-more')).toBeNull();
  });

  it('says so when there is none yet', async () => {
    fetchMock.mockResolvedValue(answer(200, { plats: [] }));
    render(<Dishes />);
    await waitFor(() => expect(find('dishes-none')).not.toBeNull());
    expect(find('dishes-none')!.textContent).toContain('You have no dish yet');
  });

  it('reads the page that follows when asked for more', async () => {
    fetchMock.mockResolvedValueOnce(answer(200, { plats: [supper], next: 'c1' }));
    render(<Dishes />);
    await waitFor(() => expect(find('dishes-more')).not.toBeNull());

    fetchMock.mockResolvedValueOnce(answer(200, { plats: [snack] }));
    tap('dishes-more');
    await waitFor(() => expect(find('dish-p2')).not.toBeNull());
    expect(urls()[1]).toBe('http://api.test/v1/plats?after=c1');
    expect(find('dish-p1')).not.toBeNull();
    expect(find('dishes-more')).toBeNull();
  });

  it('searches what is typed, once it is typed', async () => {
    fetchMock.mockResolvedValue(answer(200, { plats: [supper, snack] }));
    render(<Dishes />);
    await waitFor(() => expect(find('dish-p2')).not.toBeNull());

    vi.useFakeTimers();
    fetchMock.mockResolvedValue(answer(200, { plats: [] }));
    type('dishes-search', 'd');
    type('dishes-search', 'dîner ');
    await vi.advanceTimersByTimeAsync(400);
    vi.useRealTimers();
    await waitFor(() => expect(find('dishes-none')).not.toBeNull());
    expect(urls()).toEqual(['http://api.test/v1/plats', 'http://api.test/v1/plats?q=d%C3%AEner']);
    expect(find('dishes-none')!.textContent).toBe('No dish is found.');
  });

  it('says what went wrong, and reads again when asked', async () => {
    fetchMock.mockResolvedValue(answer(499));
    render(<Dishes />);
    await waitFor(() => expect(find('dishes-error')).not.toBeNull());

    fetchMock.mockResolvedValue(answer(200, { plats: [supper] }));
    tap('dishes-retry');
    await waitFor(() => expect(find('dish-p1')).not.toBeNull());
    expect(find('dishes-error')).toBeNull();
  });

  it('opens a dish and the form on screens of their own', async () => {
    fetchMock.mockResolvedValue(answer(200, { plats: [supper] }));
    render(<Dishes />);
    await waitFor(() => expect(find('dish-p1')).not.toBeNull());
    tap('dish-p1');
    tap('dishes-new');
    const schemes = open.mock.calls.map(([asked]) => asked.scheme as string);
    expect(schemes[0]).toContain('bundle=dish.lynx.bundle');
    expect(schemes[0]).toContain('id=p1');
    expect(schemes[1]).toContain('bundle=dish-edit.lynx.bundle');
    expect(schemes[1]).not.toContain('id=');
  });

  it('reads the list again once another screen wrote a dish or a recipe, and not otherwise', async () => {
    fetchMock.mockResolvedValue(answer(200, { plats: [] }));
    render(<Dishes />);
    await waitFor(() => expect(find('dishes-none')).not.toBeNull());

    show();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(fetchMock).toHaveBeenCalledTimes(1);

    fetchMock.mockResolvedValue(answer(200, { plats: [supper] }));
    await noteChange('plats');
    show();
    await waitFor(() => expect(find('dish-p1')).not.toBeNull());

    // A recipe that was deleted left the dish.
    fetchMock.mockResolvedValue(answer(200, { plats: [{ ...supper, recipes: [soup] }] }));
    await new Promise((resolve) => setTimeout(resolve, 2));
    await noteChange('recipes');
    show();
    await waitFor(() =>
      expect(find('dish-p1')!.querySelector('.rcard__meta')!.textContent).toBe('1 recipe')
    );
  });

  it('shows the dishes as the device keeps them while the api cannot be reached', async () => {
    fetchMock.mockResolvedValue(answer(200, { plats: [supper, snack] }));
    const first = render(<Dishes />);
    await waitFor(() => expect(kept.get('read.plats')).toBeTruthy());
    first.unmount();

    fetchMock.mockResolvedValue(answer(499));
    render(<Dishes />);
    await waitFor(() => expect(find('dishes-offline')).not.toBeNull());
    expect(find('dish-p1')).not.toBeNull();
    expect(find('dish-p2')).not.toBeNull();
    expect(find('dishes-error')).toBeNull();
  });

  it('no longer lists a dish that waits to be deleted', async () => {
    kept.set('read.plats', JSON.stringify({ plats: [supper, snack] }));
    fetchMock.mockResolvedValue(answer(499));
    await say({ kind: 'plat.delete', id: 'p1' });
    render(<Dishes />);
    await waitFor(() => expect(find('dish-p2')).not.toBeNull());
    await waitFor(() => expect(find('dish-p1')).toBeNull());
  });
});
