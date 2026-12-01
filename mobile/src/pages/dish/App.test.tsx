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
import { answer, asked, find, refusal, tap } from '../../test/screen.js';
import { waitingWrites } from '../../lib/waiting.js';
import { App } from './App.js';

const soup = {
  id: 'r1',
  title: 'Soup',
  prep_minutes: 5,
  cook_minutes: 20,
  servings: 2,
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
const supper = { id: 'p1', name: 'Supper', recipes: [bread, soup], created_at: 3, updated_at: 3 };

const fetchMock = vi.fn<typeof fetch>();

beforeEach(() => {
  open.mockReset();
  close.mockReset();
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'fr-FR', pageQuery: { id: 'p1' } };
});

afterEach(() => vi.unstubAllGlobals());

describe('dish', () => {
  it('shows the dish and its recipes, in the order they are served', async () => {
    fetchMock.mockResolvedValue(answer(200, supper));
    const { container } = render(<App />);
    await waitFor(() => expect(find('dish-name')).not.toBeNull());
    expect(asked(fetchMock)[0]!.url).toBe('http://api.test/v1/plats/p1');
    expect(find('dish-name')!.textContent).toBe('Supper');
    const titles = [...container.querySelectorAll('.pcard__title')].map((el) => el.textContent);
    expect(titles).toEqual(['Bread', 'Soup']);
    expect(find('dish-no-recipe')).toBeNull();
  });

  it('says so when its recipes are all gone', async () => {
    fetchMock.mockResolvedValue(answer(200, { ...supper, recipes: [] }));
    render(<App />);
    await waitFor(() => expect(find('dish-no-recipe')).not.toBeNull());
    expect(find('dish-no-recipe')!.textContent).toContain('Ce plat n’a plus de recette');
  });

  it('puts the dish on the list, and leaves the settings to the api when they are not read', async () => {
    fetchMock.mockResolvedValue(answer(200, supper));
    render(<App />);
    await waitFor(() => expect(find('dish-list')).not.toBeNull());

    fetchMock.mockResolvedValue(answer(499));
    tap('dish-list');
    await waitFor(() => expect(find('dish-list-card')).not.toBeNull());
    // Cancelled, nothing is asked of the list.
    tap('dish-list-cancel');
    expect(find('dish-list-card')).toBeNull();

    tap('dish-list');
    await waitFor(() => expect(find('dish-list-confirm')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(201, { id: 'e1', servings: 4, plat: supper }));
    tap('dish-list-confirm');
    await waitFor(() => expect(find('dish-listed')).not.toBeNull());
    const sent = asked(fetchMock).at(-1)!;
    expect(`${sent.method} ${sent.url}`).toBe('POST http://api.test/v1/list/entries');
    expect(sent.body).toEqual({ plat_id: 'p1' });
    expect(kept.has('changed.list')).toBe(true);
  });

  it('has no list to put a dish made of nothing on', async () => {
    fetchMock.mockResolvedValue(answer(200, { ...supper, recipes: [] }));
    render(<App />);
    await waitFor(() => expect(find('dish-no-recipe')).not.toBeNull());
    expect(find('dish-list')).toBeNull();
  });

  it('opens one of its recipes, and the form on the dish', async () => {
    fetchMock.mockResolvedValue(answer(200, supper));
    render(<App />);
    await waitFor(() => expect(find('dish-edit')).not.toBeNull());
    tap('recipe-r1');
    tap('dish-edit');
    const schemes = open.mock.calls.map(([asked]) => asked.scheme as string);
    expect(schemes[0]).toContain('bundle=recipe.lynx.bundle');
    expect(schemes[0]).toContain('id=r1');
    expect(schemes[1]).toContain('bundle=dish-edit.lynx.bundle');
    expect(schemes[1]).toContain('id=p1');
  });

  it('reads the dish again when it is back in front', async () => {
    fetchMock.mockResolvedValue(answer(200, supper));
    render(<App />);
    await waitFor(() => expect(find('dish-name')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(200, { ...supper, name: 'Late supper' }));
    lynx.getJSModule('GlobalEventEmitter').emit('onShow', []);
    await waitFor(() => expect(find('dish-name')!.textContent).toBe('Late supper'));
  });

  it('deletes the dish once it is confirmed, and leaves', async () => {
    fetchMock.mockResolvedValue(answer(200, supper));
    render(<App />);
    await waitFor(() => expect(find('dish-delete')).not.toBeNull());
    tap('dish-delete');
    expect(asked(fetchMock)).toHaveLength(1);
    tap('dish-delete-cancel');
    expect(find('dish-delete-confirm')).toBeNull();

    tap('dish-delete');
    fetchMock.mockResolvedValue(answer(204));
    tap('dish-delete-confirm');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    const sent = asked(fetchMock)[1]!;
    expect([sent.method, sent.url]).toEqual(['DELETE', 'http://api.test/v1/plats/p1']);
    // The list is told to read itself again.
    expect(kept.get('changed.plats')).toBeTruthy();
  });

  it('says so when the dish is not deleted', async () => {
    fetchMock.mockResolvedValue(answer(200, supper));
    render(<App />);
    await waitFor(() => expect(find('dish-delete')).not.toBeNull());
    tap('dish-delete');
    fetchMock.mockResolvedValue(refusal(503, 'writes_paused', 'Réessayez dans un instant.'));
    tap('dish-delete-confirm');
    await waitFor(() => expect(find('dish-error')).not.toBeNull());
    expect(find('dish-error')!.textContent).toBe('Réessayez dans un instant.');
    expect(close).not.toHaveBeenCalled();
    expect(find('dish-name')).not.toBeNull();
  });

  it('shows nothing of a dish that no longer exists', async () => {
    fetchMock.mockResolvedValue(refusal(404, 'plat_not_found', 'Ce plat n’existe pas.'));
    render(<App />);
    await waitFor(() => expect(find('dish-error')).not.toBeNull());
    expect(find('dish-error')!.textContent).toBe('Ce plat n’existe pas.');
    expect(find('dish-name')).toBeNull();
    expect(find('dish-retry')).toBeNull();
    tap('dish-back');
    expect(close).toHaveBeenCalledOnce();
  });

  it('shows the dish as the device keeps it while the api cannot be reached', async () => {
    // Never opened, but read with the dishes.
    kept.set('read.plats', JSON.stringify({ plats: [supper] }));
    fetchMock.mockResolvedValue(answer(499));
    render(<App />);
    await waitFor(() => expect(find('dish-error')).not.toBeNull());
    expect(find('dish-name')!.textContent).toBe('Supper');
    expect(find('dish-error')!.textContent).toBe('Affiché tel que lu la dernière fois.');
    expect(find('dish-retry')).toBeNull();
  });

  it('deletes the dish without a connection, for the api to be told later', async () => {
    fetchMock.mockResolvedValue(answer(200, supper));
    render(<App />);
    await waitFor(() => expect(find('dish-name')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(499));
    tap('dish-delete');
    tap('dish-delete-confirm');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    expect((await waitingWrites()).map((one) => one.write)).toEqual([
      { kind: 'plat.delete', id: 'p1' },
    ]);
    expect(kept.get('changed.plats')).toBeTruthy();
  });
});
