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
import { answer, asked, find, refusal, tap, type } from '../../test/screen.js';
import { App } from './App.js';

const fetchMock = vi.fn<typeof fetch>();

beforeEach(() => {
  open.mockReset();
  open.mockImplementation((_asked: unknown, done: (res: { code: number }) => void) =>
    done({ code: 1 })
  );
  close.mockReset();
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US' };
});

afterEach(() => vi.unstubAllGlobals());

describe('recipe import', () => {
  it('imports the page at the address and makes way for the recipe', async () => {
    render(<App />);
    type('import-url', ' https://example.com/pancakes ');
    fetchMock.mockResolvedValue(answer(201, { id: 'r9', title: 'Pancakes' }));
    tap('import-submit');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    const sent = asked(fetchMock)[0]!;
    expect([sent.method, sent.url]).toEqual(['POST', 'http://api.test/v1/recipes/import']);
    expect(sent.body).toEqual({ url: 'https://example.com/pancakes' });
    const { scheme, options } = open.mock.calls[0]![0];
    expect(scheme).toContain('bundle=recipe.lynx.bundle');
    expect(scheme).toContain('id=r9');
    expect(options.replace).toBe(true);
    expect(kept.get('changed.recipes')).toBeTruthy();
  });

  it('says a page without a recipe as the api words it', async () => {
    render(<App />);
    type('import-url', 'https://example.com/');
    fetchMock.mockResolvedValue(
      refusal(422, 'no_recipe_on_page', 'No recipe was found on this page.')
    );
    tap('import-submit');
    await waitFor(() => expect(find('import-error')).not.toBeNull());
    expect(find('import-error')!.textContent).toBe('No recipe was found on this page.');
    expect(open).not.toHaveBeenCalled();
    // The form takes another address.
    fetchMock.mockResolvedValue(answer(201, { id: 'r9' }));
    tap('import-submit');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
  });

  it('says under the field what is wrong with the address', async () => {
    const { container } = render(<App />);
    type('import-url', 'pancakes');
    fetchMock.mockResolvedValue(
      refusal(422, 'validation_failed', 'Some fields are not valid.', [
        { field: 'url', code: 'invalid_url', message: 'This is not the address of a page.' },
      ])
    );
    tap('import-submit');
    await waitFor(() => expect(container.querySelector('.field__error')).not.toBeNull());
    expect(container.querySelector('.field__error')!.textContent).toBe(
      'This is not the address of a page.'
    );
    expect(find('import-error')).toBeNull();
  });

  it('goes back when the recipe cannot take the place of the form', async () => {
    open.mockImplementation((_asked: unknown, done: (res: { code: number; msg: string }) => void) =>
      done({ code: 0, msg: 'no' })
    );
    render(<App />);
    type('import-url', 'https://example.com/pancakes');
    fetchMock.mockResolvedValue(answer(201, { id: 'r9' }));
    tap('import-submit');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
  });
});
