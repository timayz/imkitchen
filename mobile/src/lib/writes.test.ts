import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { store } = vi.hoisted(() => ({ store: new Map<string, string>() }));
vi.mock('sparkling-storage', () => ({
  getItem: (asked: { key: string }, answer: (res: unknown) => void) =>
    answer({ code: 1, data: { data: store.get(asked.key) } }),
  setItem: (asked: { key: string; data: string }, answer: (res: unknown) => void) => {
    store.set(asked.key, asked.data);
    answer({ code: 1 });
  },
}));
vi.mock('sparkling-timer-alarm', () => ({ schedule: vi.fn(), cancel: vi.fn() }));
vi.mock('./secure-store.js', () => ({
  secretGet: vi.fn(async () => null),
  secretSet: vi.fn(async () => {}),
  secretRemove: vi.fn(async () => {}),
}));

import { answer, asked, refusal } from '../test/screen.js';
import { ApiError } from './api/client.js';
import type { List } from './api/list.js';
import { claimKitchen } from './cooking.js';
import { keepRead, keptRead } from './reads.js';
import {
  type Waiting,
  overAisles,
  overList,
  overPlats,
  overSettings,
  overTutorial,
  refusedWrites,
  waitingWrites,
} from './waiting.js';
import { readSettings, say, sendWrites } from './writes.js';

const bread = {
  id: 'r2',
  title: 'Bread',
  prep_minutes: 0,
  cook_minutes: 0,
  servings: 1,
  created_at: 1,
  updated_at: 1,
};
const supper = { id: 'p1', name: 'Supper', recipes: [bread], created_at: 3, updated_at: 3 };
const monday = { id: 'e1', servings: 4, plat: supper };
const tuesday = { id: 'e2', servings: 1, recipe: bread };
const standing = { list: { servings: 4, meals: 7 } };

const fetchMock = vi.fn<typeof fetch>();

/** What the Lynx `fetch` answers when the api cannot be reached. */
const unreachable = () => answer(499);

/** What the api was sent, the reads left out. */
function commands(): string[] {
  return asked(fetchMock)
    .filter((one) => one.method !== 'GET')
    .map((one) => `${one.method} ${one.url.replace('http://api.test', '')}`);
}

function kinds(waiting: Waiting[]): string[] {
  return waiting.map((one) => one.write.kind);
}

beforeEach(() => {
  store.clear();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US', theme: 'light' };
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('a command that can wait', () => {
  it('is sent at once when the api answers, and what is kept says so', async () => {
    await keepRead('list', { entries: [monday, tuesday] });
    fetchMock.mockResolvedValue(answer(204));
    expect(await say({ kind: 'list.remove', entry: 'e1' })).toBe('sent');
    expect(commands()).toEqual(['DELETE /v1/list/entries/e1']);
    expect(await waitingWrites()).toEqual([]);
    expect(await keptRead<List>('list')).toEqual({ entries: [tuesday] });
    // The other bundles are told to read the list again.
    expect(store.get('changed.list')).toBeTruthy();
  });

  it('waits when the api cannot be reached, and is sent once it answers again', async () => {
    await keepRead('list', { entries: [monday, tuesday] });
    fetchMock.mockResolvedValue(unreachable());
    expect(await say({ kind: 'list.remove', entry: 'e1' })).toBe('waiting');
    expect(kinds(await waitingWrites())).toEqual(['list.remove']);
    // What the api last said is kept as it said it.
    expect(await keptRead<List>('list')).toEqual({ entries: [monday, tuesday] });

    // Still unreachable: it still waits.
    await sendWrites();
    expect(kinds(await waitingWrites())).toEqual(['list.remove']);

    fetchMock.mockReset();
    fetchMock.mockResolvedValue(answer(204));
    await sendWrites();
    expect(commands()).toEqual(['DELETE /v1/list/entries/e1']);
    expect(await waitingWrites()).toEqual([]);
    expect(await keptRead<List>('list')).toEqual({ entries: [tuesday] });
  });

  it('is sent after those that wait, in the order they were made', async () => {
    fetchMock.mockResolvedValue(unreachable());
    await say({ kind: 'list.add', body: { recipe_id: 'r2', servings: 2 }, recipe: bread });
    await say({ kind: 'plat.delete', id: 'p1' });
    fetchMock.mockReset();
    fetchMock.mockImplementation(async (_url, init) =>
      init?.method === 'POST' ? answer(201, { id: 'e9', servings: 2, recipe: bread }) : answer(204)
    );
    // The api answers again, and something waits: this one waits its turn.
    expect(await say({ kind: 'list.remove', entry: 'e1' })).toBe('waiting');
    expect(fetchMock).not.toHaveBeenCalled();

    await sendWrites();
    expect(commands()).toEqual([
      'POST /v1/list/entries',
      'DELETE /v1/plats/p1',
      'DELETE /v1/list/entries/e1',
    ]);
    // Only what the api takes is sent: not what showed the meal meanwhile.
    expect(asked(fetchMock)[0]!.body).toEqual({ recipe_id: 'r2', servings: 2 });
    expect(await waitingWrites()).toEqual([]);
  });

  it('rejects with what the api refuses, and does not wait', async () => {
    fetchMock.mockResolvedValue(refusal(422, 'validation_failed', 'Some fields are not valid.'));
    const body = { servings: 'many', meals: 7 };
    await expect(say({ kind: 'settings.list', body })).rejects.toBeInstanceOf(ApiError);
    expect(await waitingWrites()).toEqual([]);
  });

  it('is dropped with a word when the api refuses it once it is sent', async () => {
    fetchMock.mockResolvedValue(unreachable());
    await say({ kind: 'list.replace', entry: 'e1', body: { recipe_id: 'r2' } });
    await say({ kind: 'tutorial.skip' });
    fetchMock.mockReset();
    fetchMock.mockImplementation(async (_url, init) =>
      init?.method === 'PUT'
        ? refusal(404, 'list_entry_not_found', 'This meal is no longer on your list.')
        : answer(204)
    );
    await sendWrites();
    // The one after it was sent all the same.
    expect(commands()).toEqual(['PUT /v1/list/entries/e1', 'POST /v1/tutorial/skip']);
    expect(await waitingWrites()).toEqual([]);
    expect(await refusedWrites()).toMatchObject([
      { kind: 'list.replace', message: 'This meal is no longer on your list.' },
    ]);
  });

  it('says nothing of a meal or a dish that was already gone', async () => {
    await keepRead('list', { entries: [monday, tuesday] });
    fetchMock.mockResolvedValue(unreachable());
    await say({ kind: 'list.remove', entry: 'e2' });
    fetchMock.mockReset();
    fetchMock.mockResolvedValue(refusal(404, 'list_entry_not_found', 'No such meal.'));
    await sendWrites();
    expect(await waitingWrites()).toEqual([]);
    expect(await refusedWrites()).toEqual([]);
    expect(await keptRead<List>('list')).toEqual({ entries: [monday] });
  });

  it('says nothing of an aisle or an item that was already gone', async () => {
    fetchMock.mockResolvedValue(unreachable());
    await say({ kind: 'aisle.rename', id: 'a1', name: 'Dairy' });
    await say({ kind: 'item.place', item: 'flour', name: 'Flour', aisle: 'a1' });
    await say({ kind: 'aisles.order', ids: ['a2', 'a1'] });

    // The aisle was removed on another device, and the list changed.
    fetchMock.mockImplementation(async (url) =>
      String(url).endsWith('/aisles')
        ? answer(204)
        : refusal(404, 'aisle_not_found', 'This aisle does not exist.')
    );
    await sendWrites();
    // The first was tried once before it waited.
    expect(commands()).toHaveLength(4);
    expect(await waitingWrites()).toEqual([]);
    expect(await refusedWrites()).toEqual([]);
  });

  it('rewrites the groceries the device keeps once the api took what was said of the aisles', async () => {
    const flour = {
      id: 'flour',
      name: 'Flour',
      amounts: [{ id: 'flour-g', unit: 'g', quantity: 350 }],
      checked: false,
    };
    store.set('groceries.items', JSON.stringify([flour]));
    store.set('groceries.aisles', JSON.stringify([{ id: 'a1', name: 'Grocery' }]));
    fetchMock.mockResolvedValue(answer(204));

    expect(await say({ kind: 'item.place', item: 'flour', name: 'Flour', aisle: 'a1' })).toBe(
      'sent'
    );
    expect(JSON.parse(store.get('groceries.items')!)).toEqual([{ ...flour, aisle_id: 'a1' }]);
    await say({ kind: 'aisle.remove', id: 'a1' });
    expect(JSON.parse(store.get('groceries.items')!)).toEqual([flour]);
    expect(JSON.parse(store.get('groceries.aisles')!)).toEqual([]);
  });

  it('waits for the same user to sign in again when the session ended', async () => {
    fetchMock.mockResolvedValue(unreachable());
    await say({ kind: 'list.remove', entry: 'e1' });
    fetchMock.mockReset();
    fetchMock.mockResolvedValue(refusal(401, 'unauthorized', 'Sign in again.'));
    await sendWrites();
    expect(kinds(await waitingWrites())).toEqual(['list.remove']);
    expect(await refusedWrites()).toEqual([]);
  });

  it('takes the place of one that said the same thing before', async () => {
    fetchMock.mockResolvedValue(unreachable());
    await say({ kind: 'settings.language', language: 'fr' });
    await say({ kind: 'tutorial.skip' });
    await say({ kind: 'settings.language', language: null });
    await say({ kind: 'tutorial.restart' });
    const waiting = await waitingWrites();
    expect(waiting.map((one) => one.write)).toEqual([
      { kind: 'settings.language', language: null },
      { kind: 'tutorial.restart' },
    ]);
  });

  it('forgets a meal that waited to be put on the list when it is taken off', async () => {
    fetchMock.mockResolvedValue(unreachable());
    await say({ kind: 'list.add', body: { recipe_id: 'r2' }, recipe: bread });
    const [added] = overList({ entries: [] }, await waitingWrites(), 4);
    expect(added).toMatchObject({ recipe: bread, servings: 4, waiting: true });
    await say({ kind: 'list.remove', entry: added!.id });
    expect(await waitingWrites()).toEqual([]);
  });

  it('is forgotten with the rest when someone else signs in', async () => {
    await claimKitchen('u1');
    await keepRead('list', { entries: [monday] });
    await keepRead('plat.p1', supper);
    fetchMock.mockResolvedValue(unreachable());
    await say({ kind: 'list.remove', entry: 'e1' });

    await claimKitchen('u1');
    expect(kinds(await waitingWrites())).toEqual(['list.remove']);
    expect(await keptRead('list')).not.toBeNull();

    await claimKitchen('u2');
    expect(await waitingWrites()).toEqual([]);
    expect(await keptRead('list')).toBeNull();
    expect(await keptRead('plat.p1')).toBeNull();
  });
});

describe('what waits, said over what the api last said', () => {
  const waiting = (...writes: Waiting['write'][]): Waiting[] =>
    writes.map((write, index) => ({ id: `w${index}`, write }));

  it('shows the list as it will be', () => {
    const shown = overList(
      { entries: [monday, tuesday] },
      waiting(
        { kind: 'list.replace', entry: 'e2', body: { plat_id: 'p1', servings: 6 }, plat: supper },
        { kind: 'list.add', body: { recipe_id: 'r2' }, recipe: bread },
        { kind: 'list.remove', entry: 'e1' }
      ),
      4
    );
    expect(shown).toEqual([
      { id: 'e2', servings: 6, recipe: undefined, plat: supper, waiting: true },
      { id: 'waiting-w1', servings: 4, recipe: bread, plat: undefined, waiting: true },
    ]);
  });

  it('takes a dish that waits to be deleted off the dishes and off the list', () => {
    const deleted = waiting({ kind: 'plat.delete', id: 'p1' });
    expect(overPlats([supper], deleted)).toEqual([]);
    expect(overList({ entries: [monday, tuesday] }, deleted)).toEqual([tuesday]);
  });

  it('shows the groceries sorted as the aisles were left', () => {
    const aisles = [
      { id: 'a1', name: 'Grocery' },
      { id: 'a2', name: 'Dairy' },
      { id: 'a3', name: 'Bakery' },
    ];
    const item = (id: string, name: string, aisle_id?: string) => ({
      id,
      name,
      amounts: [],
      checked: false,
      ...(aisle_id ? { aisle_id } : {}),
    });
    const items = [item('f1', 'Flour'), item('f2', 'flour '), item('m', 'milk', 'a2')];
    const sorted = overAisles({ items, aisles }, [
      ...waiting({ kind: 'aisle.rename', id: 'a1', name: 'Épicerie' }),
      // The aisles it does not name come after, as they were.
      ...waiting({ kind: 'aisles.order', ids: ['a3', 'gone'] }),
      // Said of the name: of the item whatever it is counted in.
      ...waiting({ kind: 'item.place', item: 'f1', name: 'Flour', aisle: 'a1' }),
      // An aisle that is no more takes nothing.
      ...waiting({ kind: 'item.place', item: 'm', name: 'milk', aisle: 'gone' }),
    ]);
    expect(sorted.aisles.map((aisle) => aisle.name)).toEqual(['Bakery', 'Épicerie', 'Dairy']);
    expect(sorted.items.map((one) => one.aisle_id)).toEqual(['a1', 'a1', 'a2']);

    const removed = overAisles(sorted, [
      ...waiting({ kind: 'aisle.remove', id: 'a1' }),
      ...waiting({ kind: 'item.place', item: 'm', name: 'milk', aisle: null }),
    ]);
    expect(removed.aisles.map((aisle) => aisle.id)).toEqual(['a3', 'a2']);
    expect(removed.items).toEqual([item('f1', 'Flour'), item('f2', 'flour '), item('m', 'milk')]);
  });

  it('places with an item those the api says go by the same', () => {
    const aisles = [{ id: 'a1', name: 'Greens' }];
    const item = (id: string, name: string, placed_as?: string) => ({
      id,
      name,
      amounts: [],
      checked: false,
      ...(placed_as ? { placed_as } : {}),
    });
    // "Tomates" and "tomate" in grams are sorted as one; one kept from
    // before the api said what it goes by is sorted by its name.
    const items = [
      item('t1', 'Tomates', 'tomate'),
      item('t2', 'tomate', 'tomate'),
      item('t3', 'Tomate'),
      item('p', 'tomato paste', 'tomato paste'),
    ];
    const sorted = overAisles({ items, aisles }, [
      ...waiting({ kind: 'item.place', item: 't1', name: 'tomate', aisle: 'a1' }),
    ]);
    expect(sorted.items.map((one) => one.aisle_id)).toEqual(['a1', 'a1', 'a1', undefined]);
  });

  it('shows the settings and the tutorial as they were set', () => {
    const set = waiting(
      { kind: 'settings.list', body: { servings: 2, meals: 'x' } },
      { kind: 'settings.language', language: 'fr' },
      { kind: 'tutorial.skip' }
    );
    expect(overSettings(standing, set)).toEqual({
      // What is not a number is the api's to refuse.
      list: { servings: 2, meals: 7 },
      language: 'fr',
    });
    const tutorial = {
      steps: [{ step: 'recipe' as const, completed: true }],
      skipped: false,
      completed: false,
    };
    expect(overTutorial(tutorial, set).skipped).toBe(true);
    expect(overTutorial(tutorial, waiting({ kind: 'tutorial.restart' }))).toEqual({
      steps: [{ step: 'recipe', completed: false }],
      skipped: false,
      completed: false,
    });
  });
});

describe('the settings', () => {
  it('are kept as the api says them, and read from there when it cannot be reached', async () => {
    fetchMock.mockResolvedValue(unreachable());
    await expect(readSettings()).rejects.toThrow();

    fetchMock.mockResolvedValue(answer(200, standing));
    expect(await readSettings()).toEqual(standing);

    fetchMock.mockResolvedValue(unreachable());
    await say({ kind: 'settings.language', language: 'fr' });
    expect(await readSettings()).toEqual({ ...standing, language: 'fr' });
  });
});
