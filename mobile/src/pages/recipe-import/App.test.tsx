import { render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { open, close, kept, show } = vi.hoisted(() => ({
  open: vi.fn(),
  close: vi.fn(),
  kept: new Map<string, string>(),
  show: vi.fn(),
}));
vi.mock('sparkling-navigation', () => ({ open, close }));
vi.mock('sparkling-web-page', () => ({ open: show }));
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
  show.mockReset();
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US' };
});

afterEach(() => vi.unstubAllGlobals());

/** What the web view answers once the person is done with the page. */
function shows(said: { page?: { url: string; html: string } | null; tooLarge?: boolean }) {
  show.mockImplementation((_asked: unknown, done: (res: unknown) => void) =>
    done({ code: 1, msg: 'ok', page: said.page ?? null, tooLarge: said.tooLarge ?? false })
  );
}

const unreachable = () =>
  refusal(422, 'page_unreachable', 'This page could not be read. Check its address.');

/** Asks for a page the api cannot read, up to the offer to open it here. */
async function refusedByTheSite() {
  render(<App />);
  type('import-url', ' https://www.allrecipes.com/recipe/1/pancakes/ ');
  fetchMock.mockResolvedValue(unreachable());
  tap('import-submit');
  await waitFor(() => expect(find('import-open')).not.toBeNull());
  fetchMock.mockReset();
}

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

  it('offers nothing more for a page the api read', async () => {
    render(<App />);
    type('import-url', 'https://example.com/');
    fetchMock.mockResolvedValue(
      refusal(422, 'no_recipe_on_page', 'No recipe was found on this page.')
    );
    tap('import-submit');
    await waitFor(() => expect(find('import-error')).not.toBeNull());
    expect(find('import-open')).toBeNull();
    expect(show).not.toHaveBeenCalled();
  });

  it('offers to open here a page the api could not read, and sends the page shown', async () => {
    await refusedByTheSite();
    expect(find('import-error')!.textContent).toBe(
      'This page could not be read. Check its address.'
    );
    expect(show).not.toHaveBeenCalled();

    shows({
      page: { url: 'https://www.allrecipes.com/recipe/1/pancakes/', html: '<html>p</html>' },
    });
    fetchMock.mockResolvedValue(answer(201, { id: 'r9', title: 'Pancakes' }));
    tap('import-open');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    const shown = show.mock.calls[0]![0];
    expect(shown.url).toBe('https://www.allrecipes.com/recipe/1/pancakes/');
    expect(shown.maxBytes).toBe(4 * 1024 * 1024);
    expect([shown.doneLabel, shown.cancelLabel]).toEqual(['Import', 'Cancel']);
    const sent = asked(fetchMock);
    expect(sent).toHaveLength(1);
    expect(sent[0]!.url).toBe('http://api.test/v1/recipes/import');
    expect(sent[0]!.body).toEqual({
      url: 'https://www.allrecipes.com/recipe/1/pancakes/',
      html: '<html>p</html>',
    });
    expect(open.mock.calls[0]![0].scheme).toContain('id=r9');
    expect(kept.get('changed.recipes')).toBeTruthy();
  });

  it('sends the page with the address it was shown at', async () => {
    await refusedByTheSite();
    shows({ page: { url: 'https://www.allrecipes.com/pancakes-recipe-1', html: '<html></html>' } });
    fetchMock.mockResolvedValue(answer(201, { id: 'r9' }));
    tap('import-open');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    expect(asked(fetchMock)[0]!.body).toEqual({
      url: 'https://www.allrecipes.com/pancakes-recipe-1',
      html: '<html></html>',
    });
  });

  it('says a page shown that holds no recipe, and still offers to open it', async () => {
    await refusedByTheSite();
    shows({ page: { url: 'https://www.allrecipes.com/', html: '<html></html>' } });
    fetchMock.mockResolvedValue(
      refusal(422, 'no_recipe_on_page', 'No recipe was found on this page.')
    );
    tap('import-open');
    await waitFor(() =>
      expect(find('import-error')?.textContent).toBe('No recipe was found on this page.')
    );
    expect(open).not.toHaveBeenCalled();
    expect(find('import-open')).not.toBeNull();
  });

  it('sends nothing when the person left the page', async () => {
    await refusedByTheSite();
    shows({ page: null });
    tap('import-open');
    await waitFor(() => expect(show).toHaveBeenCalledOnce());
    // Free to open it again.
    shows({ page: { url: 'https://www.allrecipes.com/', html: '<html></html>' } });
    fetchMock.mockResolvedValue(answer(201, { id: 'r9' }));
    await waitFor(() => {
      tap('import-open');
      expect(show).toHaveBeenCalledTimes(2);
    });
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    expect(asked(fetchMock)).toHaveLength(1);
  });

  it('says a page too heavy for the api, and sends nothing', async () => {
    await refusedByTheSite();
    shows({ tooLarge: true });
    tap('import-open');
    await waitFor(() =>
      expect(find('import-error')?.textContent).toBe(
        'This page is too heavy to be imported: it weighs more than 4 MB.'
      )
    );
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('imports at once the page shared to the app', async () => {
    lynx.__globalProps = {
      language: 'en-US',
      pageQuery: { url: 'https://example.com/shared' },
    };
    fetchMock.mockResolvedValue(answer(201, { id: 'r9' }));
    render(<App />);
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    expect(asked(fetchMock)[0]!.body).toEqual({ url: 'https://example.com/shared' });
  });
});

describe('recipe import, opened from the form of a dish', () => {
  it('hands the recipe it imported to that form, and goes back to it', async () => {
    lynx.__globalProps = { ...lynx.__globalProps, pageQuery: { for: 'asked-1' } };
    render(<App />);
    type('import-url', 'https://example.com/pancakes');
    fetchMock.mockResolvedValue(answer(201, { id: 'r9', title: 'Pancakes', servings: 2 }));
    tap('import-submit');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    expect(open).not.toHaveBeenCalled();
    const handed = JSON.parse(kept.get('dish.lacking')!);
    expect(handed.asked).toBe('asked-1');
    expect(handed.recipe).toMatchObject({ id: 'r9', title: 'Pancakes' });
    expect(kept.get('changed.recipes')).toBeTruthy();
  });
});
