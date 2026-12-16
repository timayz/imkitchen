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

import type { Item } from '../../lib/api/groceries.js';
import { setOffline } from '../../lib/api/reachability.js';
import { forgetSessionInMemory } from '../../lib/session.js';
import { answer, asked, comeBack, find, refusal, tap } from '../../test/screen.js';
import { Groceries } from './Groceries.js';

const eggs: Item = {
  id: 'eggs',
  name: 'eggs',
  amounts: [{ id: 'eggs', quantity: 2 }],
  checked: false,
};
const flour: Item = {
  id: 'flour',
  name: 'flour',
  amounts: [
    { id: 'flour-g', unit: 'g', quantity: 350, adjusted_quantity: 500 },
    { id: 'flour-kg', unit: 'kg', quantity: 0.5 },
    { id: 'flour-cups', unit: 'cups', quantity: 2 },
  ],
  checked: true,
};
const salt: Item = { id: 'salt', name: 'salt', amounts: [{ id: 'salt' }], checked: false };

const fetchMock = vi.fn<typeof fetch>();

/** An api whose groceries are `items`, checked as it is then told. */
function api(items: Item[]) {
  let now = items;
  fetchMock.mockImplementation(async (url, init) => {
    const method = init?.method ?? 'GET';
    if (method === 'GET') return answer(200, { items: now });
    const id = String(url).split('/').at(-2);
    now = now.map((item) => (item.id === id ? { ...item, checked: method === 'PUT' } : item));
    return answer(204);
  });
}

/** What the api was sent, the reads left out. */
function commands(): string[] {
  return asked(fetchMock)
    .filter((one) => one.method !== 'GET')
    .map((one) => `${one.method} ${one.url.replace('http://api.test', '')}`);
}

function texts(container: Element, selector: string): (string | null)[] {
  return [...container.querySelectorAll(selector)].map((el) => el.textContent);
}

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

describe('groceries', () => {
  it('shows what the list takes, and what is in the basket', async () => {
    api([eggs, flour, salt]);
    const { container } = render(<Groceries />);
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());
    expect(asked(fetchMock).map((one) => one.url)).toEqual(['http://api.test/v1/groceries']);
    expect(texts(container, '.grocery__name')).toEqual(['eggs', 'flour', 'salt']);
    // One row for a thing, with every amount of it, each in its unit: what
    // the user buys, and what the list calls for when it is not the same.
    expect(texts(container, '.grocery__amount')).toEqual(['2', '500 g, 0.5 kg, 2 cups']);
    expect(texts(container, '.grocery__called-for')).toEqual([
      'the list calls for 350 g, 0.5 kg, 2 cups',
    ]);
    expect(texts(container, '.grocery__name--checked')).toEqual(['flour']);
    expect(find('groceries-count')!.textContent).toBe('1 / 3 in the basket');
    expect(find('grocery-flour')!.getAttribute('accessibility-label')).toBe(
      'flour, 500 g, 0.5 kg, 2 cups, in the basket'
    );
    expect(find('groceries-none')).toBeNull();
    // How far along the shop is, and that there is still something to buy.
    expect(find('groceries-meter')!.querySelector('.meter__fill')!.getAttribute('style')).toContain(
      '33%'
    );
    expect(find('groceries-all-in')).toBeNull();
  });

  it('says so once everything is in the basket', async () => {
    api([{ ...flour, checked: true }]);
    render(<Groceries />);
    await waitFor(() => expect(find('groceries-all-in')).not.toBeNull());
    expect(find('groceries-count')!.textContent).toBe('1 / 1 in the basket');
  });

  it('says so when the list takes nothing', async () => {
    api([]);
    render(<Groceries />);
    await waitFor(() => expect(find('groceries-none')).not.toBeNull());
    expect(find('groceries-count')).toBeNull();
    expect(find('groceries')).toBeNull();
  });

  it('checks an item at once, and tells the api', async () => {
    api([eggs, salt]);
    const { container } = render(<Groceries />);
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());

    tap('grocery-eggs');
    expect(texts(container, '.grocery__name--checked')).toEqual(['eggs']);
    await waitFor(() => expect(commands()).toEqual(['PUT /v1/groceries/items/eggs/check']));
    expect(find('groceries-count')!.textContent).toBe('1 / 2 in the basket');
    // The tap is one request: the groceries are not read again.
    expect(asked(fetchMock)).toHaveLength(2);

    tap('grocery-eggs');
    expect(texts(container, '.grocery__name--checked')).toEqual([]);
    await waitFor(() => expect(commands()).toHaveLength(2));
    expect(commands()[1]).toBe('DELETE /v1/groceries/items/eggs/check');
    expect(find('groceries-offline')).toBeNull();
    expect(find('groceries-error')).toBeNull();
  });

  it('shows the groceries the device keeps without a connection, checked as they were left', async () => {
    api([eggs, salt]);
    const first = render(<Groceries />);
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());
    first.unmount();

    // The app starts again, without a connection.
    fetchMock.mockResolvedValue(answer(499));
    const { container } = render(<Groceries />);
    await waitFor(() => expect(find('groceries-offline')).not.toBeNull());
    expect(find('groceries-offline')!.textContent).toContain('Shown as last read');
    expect(texts(container, '.grocery__name')).toEqual(['eggs', 'salt']);
    expect(find('groceries-error')).toBeNull();

    tap('grocery-salt');
    expect(texts(container, '.grocery__name--checked')).toEqual(['salt']);
    await waitFor(() =>
      expect(find('groceries-offline')!.textContent).toBe(
        '1 item will be sent once the connection is back.'
      )
    );
    // The api was asked to take it, in vain.
    expect(commands()).toEqual(['PUT /v1/groceries/items/salt/check']);
  });

  it('sends what was checked without a connection once the api answers again', async () => {
    api([eggs, salt]);
    const first = render(<Groceries />);
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(499));
    tap('grocery-salt');
    await waitFor(() => expect(find('groceries-offline')).not.toBeNull());
    first.unmount();

    // The app starts again: the item is still checked, and still waits.
    const { container } = render(<Groceries />);
    await waitFor(() => expect(find('groceries-offline')).not.toBeNull());
    expect(texts(container, '.grocery__name--checked')).toEqual(['salt']);

    api([eggs, salt]);
    fetchMock.mockClear();
    comeBack();
    await waitFor(() => expect(commands()).toEqual(['PUT /v1/groceries/items/salt/check']));
    await waitFor(() => expect(find('groceries-offline')).toBeNull());
    expect(texts(container, '.grocery__name--checked')).toEqual(['salt']);
  });

  it('reads the groceries again when it is back in front', async () => {
    api([eggs]);
    const { container } = render(<Groceries />);
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());

    // Checked on another device, and the list has changed.
    api([{ ...eggs, checked: true }, salt]);
    comeBack();
    await waitFor(() => expect(find('grocery-salt')).not.toBeNull());
    expect(texts(container, '.grocery__name--checked')).toEqual(['eggs']);
  });

  it('sends what was checked without a connection together, in one request', async () => {
    api([eggs, salt]);
    render(<Groceries />);
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(499));
    tap('grocery-salt');
    tap('grocery-eggs');
    await waitFor(() =>
      expect(find('groceries-offline')!.textContent).toBe(
        '2 items will be sent once the connection is back.'
      )
    );

    api([eggs, salt]);
    fetchMock.mockClear();
    comeBack();
    await waitFor(() => expect(find('groceries-offline')).toBeNull());
    expect(asked(fetchMock).map((one) => `${one.method} ${one.url}`)).toEqual([
      'GET http://api.test/v1/groceries',
      'PUT http://api.test/v1/groceries/checks',
    ]);
    expect(asked(fetchMock)[1]!.body).toEqual({
      items: [
        { id: 'salt', checked: true },
        { id: 'eggs', checked: true },
      ],
    });
  });

  it('asks nothing while another tab is shown, and reads again when it comes back', async () => {
    api([eggs]);
    const { rerender } = render(<Groceries active={true} />);
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());

    rerender(<Groceries active={false} />);
    comeBack();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(fetchMock).toHaveBeenCalledTimes(1);

    // The list changed on another tab meanwhile.
    api([eggs, salt]);
    rerender(<Groceries active={true} />);
    await waitFor(() => expect(find('grocery-salt')).not.toBeNull());
  });

  it('says what the api refused, and asks again', async () => {
    fetchMock.mockResolvedValue(refusal(503, 'unavailable', 'Try again in a moment.'));
    render(<Groceries />);
    await waitFor(() => expect(find('groceries-error')).not.toBeNull());
    expect(find('groceries-error')!.textContent).toBe('Try again in a moment.');

    api([eggs]);
    tap('groceries-retry');
    await waitFor(() => expect(find('grocery-eggs')).not.toBeNull());
    expect(find('groceries-error')).toBeNull();
  });
});
