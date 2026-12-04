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
vi.mock('./secure-store.js', () => ({
  secretGet: vi.fn(async () => null),
  secretSet: vi.fn(async () => {}),
  secretRemove: vi.fn(async () => {}),
}));

import { answer, asked, refusal } from '../test/screen.js';
import { NetworkError } from './api/client.js';
import type { Item } from './api/groceries.js';
import { setOffline } from './api/reachability.js';
import { check, keptGroceries, sendChecks, syncGroceries, tellChecks } from './groceries.js';

const flour: Item = {
  id: 'flour',
  name: 'flour',
  amounts: [{ id: 'flour-g', unit: 'g', quantity: 350 }],
  checked: false,
};
const salt: Item = { id: 'salt', name: 'salt', amounts: [{ id: 'salt' }], checked: false };

const fetchMock = vi.fn<typeof fetch>();

/** An api whose groceries are `items`, and which takes every command. */
function api(items: Item[]) {
  fetchMock.mockImplementation(async (_url, init) =>
    (init?.method ?? 'GET') === 'GET' ? answer(200, { items }) : answer(204)
  );
}

/** What the api was sent, the reads left out. */
function commands(): string[] {
  return asked(fetchMock)
    .filter((one) => one.method !== 'GET')
    .map((one) => `${one.method} ${one.url.replace('http://api.test', '')}`);
}

beforeEach(() => {
  store.clear();
  setOffline(false);
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US', theme: 'light' };
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('groceries', () => {
  it('keeps the groceries as the api says them', async () => {
    expect(await keptGroceries()).toBeNull();
    api([flour, salt]);
    expect(await syncGroceries()).toEqual({ items: [flour, salt], aisles: [], waiting: 0 });
    expect(await keptGroceries()).toEqual({ items: [flour, salt], aisles: [], waiting: 0 });
    expect(commands()).toEqual([]);
  });

  it('tells the api what was checked, and keeps it as taken', async () => {
    api([flour, salt]);
    await syncGroceries();
    await check(flour, true);
    const kept = await syncGroceries();
    expect(commands()).toEqual(['PUT /v1/groceries/items/flour/check']);
    expect(kept).toEqual({ items: [{ ...flour, checked: true }, salt], aisles: [], waiting: 0 });

    // Nothing waits: the api is not told twice.
    await sendChecks();
    expect(commands()).toHaveLength(1);
  });

  it('keeps what was checked without a connection, and sends it once the api is back', async () => {
    api([flour, salt]);
    await syncGroceries();

    fetchMock.mockResolvedValue(answer(499));
    await check(flour, true);
    await check(salt, true);
    await expect(syncGroceries()).rejects.toBeInstanceOf(NetworkError);
    expect(await keptGroceries()).toEqual({
      items: [
        { ...flour, checked: true },
        { ...salt, checked: true },
      ],
      aisles: [],
      waiting: 2,
    });
    await sendChecks();
    expect(commands()).toEqual([]);

    // Together: one request for the two of them.
    api([flour, salt]);
    await sendChecks();
    expect(commands()).toEqual(['PUT /v1/groceries/checks']);
    expect(asked(fetchMock).at(-1)!.body).toEqual({
      items: [
        { id: 'flour', checked: true },
        { id: 'salt', checked: true },
      ],
    });
    expect((await keptGroceries())!.waiting).toBe(0);
    expect((await keptGroceries())!.items.map((item) => item.checked)).toEqual([true, true]);
  });

  it('sends only the last thing said of an item', async () => {
    api([{ ...flour, checked: true }]);
    await syncGroceries();
    await check(flour, false);
    await check(flour, true);
    // As the api already has it: there is nothing to tell.
    expect(await syncGroceries()).toEqual({
      items: [{ ...flour, checked: true }],
      aisles: [],
      waiting: 0,
    });
    expect(commands()).toEqual([]);

    await check(flour, true);
    await check(flour, false);
    await syncGroceries();
    expect(commands()).toEqual(['DELETE /v1/groceries/items/flour/check']);
  });

  it('forgets what was said of an item the list no longer calls for as it did', async () => {
    api([flour, salt]);
    await syncGroceries();
    fetchMock.mockResolvedValue(answer(499));
    await check(flour, true);
    await check(salt, true);
    await syncGroceries().catch(() => {});

    // Meanwhile the list changed: more flour, and no salt.
    const more = { ...flour, amounts: [{ id: 'flour-g', unit: 'g', quantity: 700 }] };
    api([more]);
    expect(await syncGroceries()).toEqual({ items: [more], aisles: [], waiting: 0 });
    expect(commands()).toEqual([]);
  });

  it('forgets what the api says is of no item', async () => {
    api([flour, salt]);
    await syncGroceries();
    await check(flour, true);
    fetchMock.mockImplementation(async (_url, init) =>
      (init?.method ?? 'GET') === 'GET'
        ? answer(200, { items: [flour, salt] })
        : refusal(404, 'grocery_item_not_found', 'Your list calls for no such item.')
    );
    const kept = await syncGroceries();
    expect(kept.waiting).toBe(0);
    expect(kept.items.map((item) => item.checked)).toEqual([false, false]);
  });

  it('keeps what the api did not take when it stops answering', async () => {
    api([flour, salt]);
    await syncGroceries();
    await check(flour, true);
    await check(salt, true);
    fetchMock.mockImplementation(async (_url, init) =>
      (init?.method ?? 'GET') === 'GET' ? answer(200, { items: [flour, salt] }) : answer(499)
    );
    await expect(syncGroceries()).rejects.toBeInstanceOf(NetworkError);
    expect(await keptGroceries()).toEqual({
      items: [
        { ...flour, checked: true },
        { ...salt, checked: true },
      ],
      aisles: [],
      waiting: 2,
    });
  });

  it('tells the api of a tap in one request, without reading or rewriting the groceries', async () => {
    api([flour, salt]);
    await syncGroceries();
    const items = store.get('groceries.items');
    fetchMock.mockClear();

    await check(flour, true);
    await tellChecks();
    expect(asked(fetchMock).map((one) => `${one.method} ${one.url}`)).toEqual([
      'PUT http://api.test/v1/groceries/items/flour/check',
    ]);
    // The items are as the api last said them; the check is kept beside.
    expect(store.get('groceries.items')).toBe(items);
    expect(await keptGroceries()).toEqual({
      items: [{ ...flour, checked: true }, salt],
      aisles: [],
      waiting: 0,
    });

    // Nothing waits: nothing more is told.
    await tellChecks();
    await sendChecks();
    expect(asked(fetchMock)).toHaveLength(1);

    // Once the api says the groceries again, they are kept as it says them.
    api([{ ...flour, checked: true }, salt]);
    fetchMock.mockClear();
    await syncGroceries();
    expect(commands()).toEqual([]);
    expect(store.get('groceries.waiting')).toBe('{}');
    expect(JSON.parse(store.get('groceries.items')!)[0].checked).toBe(true);
  });

  it('lets what the api took stand over a read that is a moment behind, and no longer', async () => {
    api([flour]);
    await syncGroceries();
    await check(flour, true);
    await tellChecks();

    // The node that answers has not heard of it yet.
    expect((await syncGroceries()).items[0]!.checked).toBe(true);
    expect(commands()).toHaveLength(1);

    // Later, unchecked is what another device said.
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(Date.now() + 10_000);
    expect((await syncGroceries()).items[0]!.checked).toBe(false);
    expect(commands()).toHaveLength(1);
    vi.useRealTimers();
  });

  it('keeps a tap the api could not be told of, to be sent later', async () => {
    api([flour]);
    await syncGroceries();
    fetchMock.mockResolvedValue(answer(499));
    await check(flour, true);
    await expect(tellChecks()).rejects.toBeInstanceOf(NetworkError);
    expect((await keptGroceries())!.waiting).toBe(1);
  });

  it('does not lose what is said of an item while the api is being told of it', async () => {
    api([flour]);
    await syncGroceries();
    await check(flour, true);

    let took: (response: Response) => void = () => {};
    fetchMock.mockImplementation((_url, init) =>
      (init?.method ?? 'GET') === 'GET'
        ? Promise.resolve(answer(200, { items: [flour] }))
        : new Promise((resolve) => (took = resolve))
    );
    const first = syncGroceries();
    await vi.waitFor(() => expect(commands()).toHaveLength(1));
    await check(flour, false);
    // Asked while the first one runs: it follows it.
    const second = syncGroceries();
    api([{ ...flour, checked: true }]);
    took(answer(204));

    expect((await first).items[0]!.checked).toBe(false);
    expect(await second).toEqual({ items: [flour], aisles: [], waiting: 0 });
    expect(commands()).toEqual([
      'PUT /v1/groceries/items/flour/check',
      'DELETE /v1/groceries/items/flour/check',
    ]);
  });
});
