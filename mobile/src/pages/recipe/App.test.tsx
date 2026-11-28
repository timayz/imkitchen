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
import { App } from './App.js';

const soup = {
  id: 'r1',
  title: 'Soup',
  description: 'Warm.',
  ingredients: [
    { name: 'water', quantity: 1.5, unit: 'l' },
    { name: 'eggs', quantity: 2 },
    { name: 'salt' },
  ],
  instructions: [{ text: 'Boil.', timer_minutes: 10 }, { text: 'Serve.' }],
  prep_minutes: 5,
  cook_minutes: 0,
  servings: 2,
  image: {
    small: { url: '/v1/images/400/a.webp', width: 400, height: 300 },
    large: { url: '/v1/images/1200/a.webp', width: 1200, height: 900 },
  },
  created_at: 1,
  updated_at: 2,
};

const fetchMock = vi.fn<typeof fetch>();

beforeEach(() => {
  open.mockReset();
  close.mockReset();
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'fr-FR', pageQuery: { id: 'r1' } };
});

afterEach(() => vi.unstubAllGlobals());

describe('recipe', () => {
  it('shows all the recipe says', async () => {
    fetchMock.mockResolvedValue(answer(200, soup));
    const { container } = render(<App />);
    await waitFor(() => expect(find('recipe-title')).not.toBeNull());
    expect(asked(fetchMock)[0]!.url).toBe('http://api.test/v1/recipes/r1');
    expect(find('recipe-title')!.textContent).toBe('Soup');
    expect(find('recipe-image')!.getAttribute('src')).toBe('http://api.test/v1/images/1200/a.webp');
    const rows = [...container.querySelectorAll('.row')].map((row) =>
      [...row.querySelectorAll('text')].map((text) => text.textContent)
    );
    expect(rows).toEqual([
      // No cooking time: the recipe says none.
      ['Préparation', '5 min'],
      ['Personnes', '2'],
      ['water', '1,5 l'],
      ['eggs', '2'],
      ['salt', ''],
    ]);
    const steps = [...find('recipe-instructions')!.querySelectorAll('.recipe__step-body')].map(
      (step) => [...step.querySelectorAll('text')].map((text) => text.textContent)
    );
    expect(steps).toEqual([['Boil.', 'Puis attendre 10 min'], ['Serve.']]);
  });

  it('opens the form on the recipe', async () => {
    fetchMock.mockResolvedValue(answer(200, soup));
    render(<App />);
    await waitFor(() => expect(find('recipe-edit')).not.toBeNull());
    tap('recipe-edit');
    const scheme = open.mock.calls[0]![0].scheme as string;
    expect(scheme).toContain('bundle=recipe-edit.lynx.bundle');
    expect(scheme).toContain('id=r1');
  });

  it('reads the recipe again when it is back in front', async () => {
    fetchMock.mockResolvedValue(answer(200, soup));
    render(<App />);
    await waitFor(() => expect(find('recipe-title')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(200, { ...soup, title: 'Hot soup' }));
    lynx.getJSModule('GlobalEventEmitter').emit('onShow', []);
    await waitFor(() => expect(find('recipe-title')!.textContent).toBe('Hot soup'));
  });

  it('deletes the recipe once it is confirmed, and leaves', async () => {
    fetchMock.mockResolvedValue(answer(200, soup));
    render(<App />);
    await waitFor(() => expect(find('recipe-delete')).not.toBeNull());
    tap('recipe-delete');
    expect(asked(fetchMock)).toHaveLength(1);
    tap('recipe-delete-cancel');
    expect(find('recipe-delete-confirm')).toBeNull();

    tap('recipe-delete');
    fetchMock.mockResolvedValue(answer(204));
    tap('recipe-delete-confirm');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    const sent = asked(fetchMock)[1]!;
    expect([sent.method, sent.url]).toEqual(['DELETE', 'http://api.test/v1/recipes/r1']);
    // The list is told to read itself again.
    expect(kept.get('changed.recipes')).toBeTruthy();
  });

  it('says so when the recipe is not deleted', async () => {
    fetchMock.mockResolvedValue(answer(200, soup));
    render(<App />);
    await waitFor(() => expect(find('recipe-delete')).not.toBeNull());
    tap('recipe-delete');
    fetchMock.mockResolvedValue(refusal(503, 'writes_paused', 'Réessayez dans un instant.'));
    tap('recipe-delete-confirm');
    await waitFor(() => expect(find('recipe-error')).not.toBeNull());
    expect(find('recipe-error')!.textContent).toBe('Réessayez dans un instant.');
    expect(close).not.toHaveBeenCalled();
    expect(find('recipe-title')).not.toBeNull();
  });

  it('shows nothing of a recipe that no longer exists', async () => {
    fetchMock.mockResolvedValue(refusal(404, 'recipe_not_found', 'Cette recette n’existe pas.'));
    render(<App />);
    await waitFor(() => expect(find('recipe-error')).not.toBeNull());
    expect(find('recipe-error')!.textContent).toBe('Cette recette n’existe pas.');
    expect(find('recipe-title')).toBeNull();
    expect(find('recipe-retry')).toBeNull();
    tap('recipe-back');
    expect(close).toHaveBeenCalledOnce();
  });

  it('opens the cooking of the recipe, and says when it was left under way', async () => {
    fetchMock.mockResolvedValue(answer(200, soup));
    render(<App />);
    await waitFor(() => expect(find('recipe-cook')).not.toBeNull());
    expect(find('recipe-cook')!.getAttribute('accessibility-label')).toBe('Cuisiner');
    tap('recipe-cook');
    const scheme = open.mock.calls[0]![0].scheme as string;
    expect(scheme).toContain('bundle=cook.lynx.bundle');
    expect(scheme).toContain('id=r1');

    // Back from the cooking screen, which keeps where the user is.
    kept.set('cooking.r1', JSON.stringify({ step: 1, timers: {}, title: 'Soup', steps: 2 }));
    lynx.getJSModule('GlobalEventEmitter').emit('onShow', []);
    await waitFor(() =>
      expect(find('recipe-cook')!.getAttribute('accessibility-label')).toBe('Reprendre la cuisine')
    );
  });

  it('has nothing to cook of a recipe without a step', async () => {
    fetchMock.mockResolvedValue(answer(200, { ...soup, instructions: [] }));
    render(<App />);
    await waitFor(() => expect(find('recipe-edit')).not.toBeNull());
    expect(find('recipe-cook')).toBeNull();
  });

  it('shows the recipe as it was last read while the api cannot be reached', async () => {
    fetchMock.mockResolvedValue(answer(200, soup));
    const first = render(<App />);
    await waitFor(() => expect(kept.get('recipe.r1')).toBeTruthy());
    first.unmount();

    fetchMock.mockResolvedValue(answer(499));
    render(<App />);
    await waitFor(() => expect(find('recipe-title')).not.toBeNull());
    expect(find('recipe-title')!.textContent).toBe('Soup');
    expect(find('recipe-error')).not.toBeNull();
    expect(find('recipe-cook')).not.toBeNull();
  });

  it('keeps nothing of a recipe it deleted', async () => {
    kept.set('cooking.r1', JSON.stringify({ step: 1, timers: {}, title: 'Soup', steps: 2 }));
    kept.set('cooking.ids', JSON.stringify(['r1']));
    fetchMock.mockResolvedValue(answer(200, soup));
    render(<App />);
    await waitFor(() => expect(kept.get('recipe.r1')).toBeTruthy());
    tap('recipe-delete');
    fetchMock.mockResolvedValue(answer(204));
    tap('recipe-delete-confirm');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    expect(kept.get('recipe.r1')).toBe('');
    expect(kept.get('cooking.r1')).toBe('');
    expect(JSON.parse(kept.get('cooking.ids')!)).toEqual([]);
  });
});
