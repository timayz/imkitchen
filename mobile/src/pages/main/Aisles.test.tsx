import { render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { kept } = vi.hoisted(() => ({ kept: new Map<string, string>() }));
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

import type { Aisle, Item } from '../../lib/api/groceries.js';
import { setOffline } from '../../lib/api/reachability.js';
import { forgetSessionInMemory } from '../../lib/session.js';
import { waitingWrites } from '../../lib/waiting.js';
import { sendWrites } from '../../lib/writes.js';
import { answer, asked, find, refusal, tap, type } from '../../test/screen.js';
import { Groceries } from './Groceries.js';

const eggs: Item = {
  id: 'eggs',
  name: 'eggs',
  amounts: [{ id: 'eggs', quantity: 2 }],
  checked: false,
};
const flour: Item = {
  id: 'flour',
  name: 'Flour',
  amounts: [{ id: 'flour-g', unit: 'g', quantity: 350 }],
  checked: false,
};
const cups: Item = {
  id: 'cups',
  name: 'flour',
  amounts: [{ id: 'cups-cups', unit: 'cups', quantity: 2 }],
  checked: false,
};
const milk: Item = {
  id: 'milk',
  name: 'milk',
  amounts: [{ id: 'milk-ml', unit: 'ml', quantity: 500 }],
  checked: true,
};

const fetchMock = vi.fn<typeof fetch>();

/** What an item goes by where it is sorted, as the api compares names. */
const named = (item: Item) => item.name.toLowerCase();

/**
 * An api whose groceries are `items` sorted into `aisles`, which it keeps
 * as it is then told; away while `away` says so.
 */
function api(items: Item[], aisles: Aisle[] = [], away = { now: false }) {
  let made = 0;
  fetchMock.mockImplementation(async (url, init) => {
    if (away.now) throw new TypeError('Network request failed');
    const method = init?.method ?? 'GET';
    const path = String(url).replace('http://api.test/v1/groceries', '');
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    if (method === 'GET') return answer(200, { items, aisles });
    if (path === '/aisles' && method === 'POST') {
      if (body.name.length > 10) {
        return refusal(422, 'validation_failed', 'Some fields are not valid.', [
          { field: 'name', code: 'length', message: 'This is too long.' },
        ]);
      }
      const aisle = { id: `made-${++made}`, name: body.name };
      aisles = [...aisles, aisle];
      return answer(201, aisle);
    }
    if (path === '/aisles' && method === 'PUT') {
      const at = (aisle: Aisle) => (body.ids as string[]).indexOf(aisle.id);
      aisles = [...aisles].sort((a, b) => at(a) - at(b));
      return answer(204);
    }
    const [, kind, id, what] = path.split('/');
    if (kind === 'aisles') {
      if (!aisles.some((aisle) => aisle.id === id)) {
        return refusal(404, 'aisle_not_found', 'This aisle does not exist.');
      }
      if (method === 'DELETE') {
        aisles = aisles.filter((aisle) => aisle.id !== id);
        items = items.map(({ aisle_id, ...item }) =>
          aisle_id === id || aisle_id === undefined ? item : { ...item, aisle_id }
        );
      } else {
        aisles = aisles.map((aisle) => (aisle.id === id ? { ...aisle, name: body.name } : aisle));
      }
      return answer(204);
    }
    if (kind === 'items' && what === 'aisle') {
      const placed = items.find((item) => item.id === id)!;
      items = items.map((item) => {
        if (named(item) !== named(placed)) return item;
        const { aisle_id: _, ...rest } = item;
        return method === 'PUT' ? { ...rest, aisle_id: body.aisle_id } : rest;
      });
      return answer(204);
    }
    return answer(204);
  });
}

/** What the api was sent, the reads left out. */
function commands(): string[] {
  return asked(fetchMock)
    .filter((one) => one.method !== 'GET')
    .map((one) => {
      const sent = one.body === undefined ? '' : ` ${JSON.stringify(one.body)}`;
      return `${one.method} ${one.url.replace('http://api.test/v1/groceries', '')}${sent}`;
    });
}

/** The groceries as the tab shows them: each aisle, and the items under it. */
function shown(container: Element): [string | null, (string | null)[]][] {
  return [...container.querySelectorAll('.groceries__aisle')].map((aisle) => [
    aisle.querySelector('.groceries__aisle-name')?.textContent ?? null,
    [...aisle.querySelectorAll('.grocery__name')].map((el) => el.textContent),
  ]);
}

/** The aisles as the tab lists them where they are kept, in their order. */
function listed(container: Element): string[] {
  return [...container.querySelectorAll('.aisle')].map((el) => el.id.replace('aisle-', ''));
}

const grocery: Aisle = { id: 'grocery', name: 'Grocery' };
const dairy: Aisle = { id: 'dairy', name: 'Dairy' };
const bakery: Aisle = { id: 'bakery', name: 'Bakery' };

beforeEach(() => {
  kept.clear();
  forgetSessionInMemory();
  setOffline(false);
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US', theme: 'light' };
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('aisles', () => {
  it('shows the groceries as one list for who has no aisle', async () => {
    api([eggs, flour]);
    const { container } = render(<Groceries />);
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());
    expect(shown(container)).toEqual([[null, ['eggs', 'Flour']]]);
    expect(find('grocery-eggs-place')).toBeNull();
    expect(find('groceries-aisles')!.textContent).toBe('Sort by aisle');
  });

  it('shows the groceries aisle by aisle, in the order of the aisles', async () => {
    api(
      [eggs, { ...flour, aisle_id: 'grocery' }, { ...milk, aisle_id: 'dairy' }],
      [dairy, bakery, grocery]
    );
    const { container } = render(<Groceries />);
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());
    // The aisle the list takes nothing of is not shown; what is in none
    // comes last.
    expect(shown(container)).toEqual([
      ['Dairy', ['milk']],
      ['Grocery', ['Flour']],
      ['No aisle', ['eggs']],
    ]);
    expect(find('groceries-aisles')!.textContent).toBe('My aisles');
    // An item is checked where it is.
    tap('grocery-flour');
    await waitFor(() => expect(commands()).toEqual(['PUT /items/flour/check']));
    expect(shown(container)[1]).toEqual(['Grocery', ['Flour']]);
  });

  it('makes, renames, orders and removes the aisles', async () => {
    api([eggs]);
    const { container } = render(<Groceries />);
    await waitFor(() => expect(find('groceries-aisles')).not.toBeNull());
    tap('groceries-aisles');
    await waitFor(() => expect(find('aisles-none')).not.toBeNull());

    // A name the api refuses is said under its field, and nothing is made.
    type('aisle-new', 'Fruits and vegetables');
    tap('aisle-make');
    await waitFor(() => expect(container.querySelector('.field__error')).not.toBeNull());
    expect(container.querySelector('.field__error')!.textContent).toBe('This is too long.');
    expect(listed(container)).toEqual([]);
    await waitFor(() => expect(find('aisle-make')!.className).not.toContain('disabled'));

    for (const [made, name] of ['Grocery', ' Dairy ', 'Bakery'].entries()) {
      type('aisle-new', name);
      tap('aisle-make');
      await waitFor(() => expect(listed(container)).toHaveLength(made + 1));
    }
    expect(commands().at(-2)).toBe('POST /aisles {"name":"Dairy"}');
    expect(listed(container)).toEqual(['made-1', 'made-2', 'made-3']);
    expect(find('aisles-none')).toBeNull();

    type('aisle-made-1-name', 'Épicerie');
    tap('aisle-made-1-rename');
    await waitFor(() => expect(commands()).toContain('PUT /aisles/made-1 {"name":"Épicerie"}'));

    // One place at a time, the first no earlier.
    tap('aisle-made-3-up');
    await waitFor(() => expect(listed(container)).toEqual(['made-1', 'made-3', 'made-2']));
    tap('aisle-made-1-up');
    expect(commands().at(-1)).toBe('PUT /aisles {"ids":["made-1","made-3","made-2"]}');

    // Removed at the second tap.
    tap('aisle-made-2-remove');
    await waitFor(() => expect(find('aisle-made-2-remove-confirm')).not.toBeNull());
    expect(commands().at(-1)).toContain('PUT /aisles ');
    tap('aisle-made-2-remove-confirm');
    await waitFor(() => expect(listed(container)).toEqual(['made-1', 'made-3']));
    expect(commands().at(-1)).toBe('DELETE /aisles/made-2');

    // Back to the groceries, which now lead to each item's aisle.
    tap('aisles-back');
    await waitFor(() => expect(find('aisles-back')).toBeNull());
    expect(find('grocery-eggs-place')).not.toBeNull();
    expect(shown(container)).toEqual([['No aisle', ['eggs']]]);
  });

  it('puts an item in an aisle, whatever it is counted in, and takes it out', async () => {
    api([eggs, cups, flour], [grocery, dairy]);
    const { container } = render(<Groceries />);
    await waitFor(() => expect(find('grocery-flour-place')).not.toBeNull());

    tap('grocery-flour-place');
    await waitFor(() => expect(find('place-title')).not.toBeNull());
    expect(find('place-title')!.textContent).toBe('Where is Flour?');
    // In no aisle yet: there is nothing to take it out of.
    expect(find('place-none')).toBeNull();
    tap('place-grocery');
    await waitFor(() => expect(find('place-title')).toBeNull());
    expect(commands()).toEqual(['PUT /items/flour/aisle {"aisle_id":"grocery"}']);
    expect(shown(container)).toEqual([
      ['Grocery', ['flour', 'Flour']],
      ['No aisle', ['eggs']],
    ]);

    tap('grocery-cups-place');
    await waitFor(() => expect(find('place-none')).not.toBeNull());
    tap('place-none');
    await waitFor(() => expect(find('place-title')).toBeNull());
    expect(commands().at(-1)).toBe('DELETE /items/cups/aisle');
    expect(shown(container)).toEqual([['No aisle', ['eggs', 'flour', 'Flour']]]);
  });

  it('keeps the aisles without a connection, and tells the api when it is back', async () => {
    const away = { now: false };
    api([eggs, flour, { ...milk, aisle_id: 'dairy' }], [grocery, dairy], away);
    const first = render(<Groceries />);
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());
    first.unmount();

    // In a shop with no signal: as the device keeps them, in their order.
    away.now = true;
    const { container } = render(<Groceries />);
    await waitFor(() => expect(find('groceries-offline')).not.toBeNull());
    expect(shown(container)).toEqual([
      ['Dairy', ['milk']],
      ['No aisle', ['eggs', 'Flour']],
    ]);

    // An item placed and the aisles ordered there wait, and are shown.
    tap('grocery-flour-place');
    await waitFor(() => expect(find('place-grocery')).not.toBeNull());
    tap('place-grocery');
    await waitFor(() => expect(find('place-title')).toBeNull());
    tap('groceries-aisles');
    await waitFor(() => expect(find('aisle-dairy-up')).not.toBeNull());
    tap('aisle-dairy-up');
    await waitFor(() => expect(listed(container)).toEqual(['dairy', 'grocery']));
    // An aisle is not made without the api, and the page says so.
    type('aisle-new', 'Bakery');
    tap('aisle-make');
    await waitFor(() => expect(find('aisle-new-error')).not.toBeNull());
    expect(listed(container)).toEqual(['dairy', 'grocery']);
    tap('aisles-back');
    await waitFor(() => expect(find('aisles-back')).toBeNull());
    expect(shown(container)).toEqual([
      ['Dairy', ['milk']],
      ['Grocery', ['Flour']],
      ['No aisle', ['eggs']],
    ]);
    expect((await waitingWrites()).map((one) => one.write.kind)).toEqual([
      'item.place',
      'aisles.order',
    ]);
    // The api answers again: it is told, in the order it was said.
    const tried = commands().length;
    away.now = false;
    await sendWrites();
    expect(commands().slice(tried)).toEqual([
      'PUT /items/flour/aisle {"aisle_id":"grocery"}',
      'PUT /aisles {"ids":["dairy","grocery"]}',
    ]);
    expect(await waitingWrites()).toEqual([]);
    const again = render(<Groceries />);
    await waitFor(() => expect(shown(again.container)).toHaveLength(3));
    expect(shown(again.container)[1]).toEqual(['Grocery', ['Flour']]);
  });
});
