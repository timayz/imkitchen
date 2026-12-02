import { fireEvent, render, waitFor } from '@lynx-js/react/testing-library';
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
import { answer, asked, comeBack, find, refusal, tap, type } from '../../test/screen.js';
import { App } from './App.js';

const soup = {
  id: 'r1',
  title: 'Soup',
  description: 'Warm.',
  ingredients: [
    { name: 'water', quantity: 1.5, unit: 'l' },
    { name: 'eggs', quantity: 2 },
    { name: 'salt', note: 'to taste' },
  ],
  // The api says which ingredients a step names, by their place.
  instructions: [
    { text: 'Boil the water with salt.', timer_minutes: 10, ingredients: [0, 2] },
    { text: 'Serve.' },
  ],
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
    const rows = (selector: string) =>
      [...container.querySelectorAll(selector)].map((row) =>
        [...row.querySelectorAll('text')].map((text) => text.textContent)
      );
    expect(rows('.recipe__fact')).toEqual([
      // No cooking time: the recipe says none.
      ['Préparation', '5 min'],
      ['Personnes', '2'],
    ]);
    // How much first, then of what.
    expect(rows('.recipe__ingredient')).toEqual([
      ['1,5 l', 'water'],
      ['2', 'eggs'],
      // And what is said of it, under its name.
      ['', 'salt', 'to taste'],
    ]);
    const steps = [...find('recipe-instructions')!.querySelectorAll('.recipe__step-body')].map(
      (step) => [...step.querySelectorAll('text')].map((text) => text.textContent)
    );
    // Each step with how much it takes of what it names.
    expect(steps).toEqual([
      ['Boil the water with salt.', '1,5 l', 'water', 'salt', 'Puis attendre 10 min'],
      ['Serve.'],
    ]);
    expect(find('recipe-step-1-uses')).toBeNull();
    expect(find('recipe-step-0-image')).toBeNull();
  });

  it('shows the picture of a step with the step', async () => {
    const image = {
      small: { url: '/v1/images/400/s.webp', width: 400, height: 300 },
      large: { url: '/v1/images/1200/s.webp', width: 1200, height: 900 },
    };
    const served = { text: 'Serve.', image, image_id: 'use-1' };
    const pictured = { ...soup, instructions: [soup.instructions[0]!, served] };
    fetchMock.mockResolvedValue(answer(200, pictured));
    render(<App />);
    await waitFor(() => expect(find('recipe-title')).not.toBeNull());
    expect(find('recipe-step-0-image')).toBeNull();
    expect(find('recipe-step-1-image')!.getAttribute('src')).toBe(
      'http://api.test/v1/images/1200/s.webp'
    );
  });

  it('shows the shape of the recipe until it is read', async () => {
    let read: (response: Response) => void = () => {};
    fetchMock.mockReturnValue(new Promise((resolve) => (read = resolve)));
    render(<App />);
    await waitFor(() => expect(find('recipe-loading')).not.toBeNull());
    read(answer(200, soup));
    await waitFor(() => expect(find('recipe-title')).not.toBeNull());
    expect(find('recipe-loading')).toBeNull();
  });

  it('keeps the step the user says they are at, and where the page was', async () => {
    fetchMock.mockResolvedValue(answer(200, soup));
    const first = render(<App />);
    await waitFor(() => expect(find('recipe-step-1')).not.toBeNull());
    expect(find('recipe-here')).toBeNull();
    tap('recipe-step-1');
    await waitFor(() => expect(find('recipe-here')).not.toBeNull());
    expect(find('recipe-step-1')!.getAttribute('class')).toContain('recipe__step--at');
    await waitFor(() =>
      expect(JSON.parse(kept.get('reading.r1')!)).toEqual({ offset: 0, step: 1 })
    );

    // The page moved, once it was laid out: where it is now is kept a
    // moment later.
    await new Promise((resolve) => setTimeout(resolve, 450));
    fireEvent(
      lynx.createSelectorQuery().select('#recipe-scroll') as unknown as Element,
      Object.assign(new Event('bindEvent:scroll'), { detail: { scrollTop: 420.4 } })
    );
    await waitFor(() =>
      expect(JSON.parse(kept.get('reading.r1')!)).toEqual({ offset: 420, step: 1 })
    );

    // Closed, by the user or by the system, and opened again: the step is
    // still the one they are at.
    first.unmount();
    render(<App />);
    await waitFor(() => expect(find('recipe-here')).not.toBeNull());
    expect(find('recipe-step-1')!.getAttribute('class')).toContain('recipe__step--at');
    // And the page is laid out where it was.
    expect(find('recipe-scroll')!.getAttribute('initial-scroll-offset')).toBe('420');

    // Tapped again, they no longer are.
    tap('recipe-step-1');
    await waitFor(() => expect(find('recipe-here')).toBeNull());
    expect(JSON.parse(kept.get('reading.r1')!)).toEqual({ offset: 420 });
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
    comeBack();
    await waitFor(() => expect(find('recipe-title')!.textContent).toBe('Hot soup'));
  });

  it('puts the recipe on the list, for as many as the settings say or as typed', async () => {
    fetchMock.mockResolvedValue(answer(200, soup));
    render(<App />);
    await waitFor(() => expect(find('recipe-list')).not.toBeNull());

    fetchMock.mockResolvedValue(answer(200, { list: { servings: 4, meals: 7 } }));
    tap('recipe-list');
    await waitFor(() => expect(find('recipe-list-servings')!.getAttribute('value')).toBe('4'));

    // What the api refuses is said under what was typed, and nothing is added.
    type('recipe-list-servings', '0');
    fetchMock.mockResolvedValue(
      refusal(422, 'validation_failed', 'Certains champs ne sont pas valides.', [
        { field: 'servings', code: 'range', message: 'Entre 1 et 1000.' },
      ])
    );
    tap('recipe-list-confirm');
    await waitFor(() =>
      expect(find('recipe-list-card')!.textContent).toContain('Entre 1 et 1000.')
    );
    expect(kept.has('changed.list')).toBe(false);

    type('recipe-list-servings', '6');
    fetchMock.mockResolvedValue(answer(201, { id: 'e1', servings: 6, recipe: soup }));
    tap('recipe-list-confirm');
    await waitFor(() => expect(find('recipe-listed')).not.toBeNull());
    const sent = asked(fetchMock).at(-1)!;
    expect(`${sent.method} ${sent.url}`).toBe('POST http://api.test/v1/list/entries');
    expect(sent.body).toEqual({ recipe_id: 'r1', servings: 6 });
    expect(find('recipe-listed')!.textContent).toBe('Le repas est sur votre liste.');
    expect(find('recipe-list-card')).toBeNull();
    // The list is told to read again.
    expect(kept.has('changed.list')).toBe(true);
    expect(close).not.toHaveBeenCalled();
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
    comeBack();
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
    await waitFor(() => expect(find('recipe-error')).not.toBeNull());
    expect(find('recipe-error')!.textContent).toBe('Affiché tel que lu la dernière fois.');
    expect(find('recipe-title')!.textContent).toBe('Soup');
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

  it('makes a dish of a recipe that is in none, in one tap', async () => {
    fetchMock.mockResolvedValue(answer(200, { ...soup, plats: [] }));
    render(<App />);
    await waitFor(() => expect(find('recipe-make-dish')).not.toBeNull());
    expect(find('recipe-no-dish')).not.toBeNull();

    // What the api refuses is said, and the dishes are told nothing.
    fetchMock.mockResolvedValue(refusal(503, 'writes_paused', 'Réessayez dans un instant.'));
    tap('recipe-make-dish');
    await waitFor(() => expect(find('recipe-dish-error')).not.toBeNull());
    expect(find('recipe-dish-error')!.textContent).toBe('Réessayez dans un instant.');
    expect(kept.has('changed.plats')).toBe(false);

    // Tapped twice, it is made a dish of once.
    let made: (response: Response) => void = () => {};
    fetchMock.mockReset();
    fetchMock.mockReturnValue(new Promise((resolve) => (made = resolve)));
    tap('recipe-make-dish');
    tap('recipe-make-dish');
    made(answer(201, { id: 'p1', name: 'Soup', recipes: [soup] }));
    await waitFor(() => expect(find('recipe-dish-done')).not.toBeNull());
    const sent = asked(fetchMock);
    expect(sent).toHaveLength(1);
    expect(`${sent[0]!.method} ${sent[0]!.url}`).toBe('POST http://api.test/v1/plats');
    // Named after the recipe, which it holds alone.
    expect(sent[0]!.body).toEqual({ name: 'Soup', recipe_ids: ['r1'] });
    expect(find('recipe-dish-done')!.textContent).toBe('Elle fait partie du plat Soup.');
    expect(find('recipe-dish-error')).toBeNull();
    // Named at once, whatever the api says of its dishes a moment later, and
    // no longer offered as it was.
    expect(find('recipe-no-dish')).toBeNull();
    expect(find('recipe-make-dish')).toBeNull();
    // The dishes are told to read again.
    expect(kept.has('changed.plats')).toBe(true);

    tap('recipe-dish-p1');
    await waitFor(() => expect(open).toHaveBeenCalledOnce());
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=dish.lynx.bundle');
    expect(open.mock.calls[0]![0].scheme).toContain('id=p1');
  });

  it('adds the recipe to a dish it is not part of yet', async () => {
    const roast = { id: 'p1', name: 'Roast', recipes: [soup], created_at: 1, updated_at: 1 };
    const feast = { id: 'p2', name: 'Feast', recipes: [], created_at: 2, updated_at: 2 };
    const late = { id: 'p3', name: 'Late', recipes: [], created_at: 0, updated_at: 0 };
    fetchMock.mockResolvedValue(answer(200, { ...soup, plats: [{ id: 'p1', name: 'Roast' }] }));
    render(<App />);
    await waitFor(() => expect(find('recipe-dish-p1')).not.toBeNull());
    expect(find('recipe-no-dish')).toBeNull();
    expect(find('recipe-make-dish')).toBeNull();

    // The dishes it could join, a page at a time: not those that hold it.
    fetchMock.mockResolvedValue(answer(200, { plats: [roast, feast], next: 'n1' }));
    tap('recipe-add-to-dish');
    await waitFor(() => expect(find('recipe-dish-pick-p2')).not.toBeNull());
    expect(asked(fetchMock).at(-1)!.url).toBe('http://api.test/v1/plats');
    expect(find('recipe-dish-pick-p1')).toBeNull();
    // A new dish can still be made of it, from here.
    expect(find('recipe-make-dish')).not.toBeNull();
    fetchMock.mockResolvedValue(answer(200, { plats: [late] }));
    tap('recipe-dish-more');
    await waitFor(() => expect(find('recipe-dish-pick-p3')).not.toBeNull());
    expect(asked(fetchMock).at(-1)!.url).toBe('http://api.test/v1/plats?after=n1');
    expect(find('recipe-dish-more')).toBeNull();

    // What the api says of the recipe is said, and the card stays.
    fetchMock.mockResolvedValue(
      refusal(422, 'validation_failed', 'Certains champs ne sont pas valides.', [
        { field: 'recipe_id', code: 'too_many', message: 'Il en faut au plus 20.' },
      ])
    );
    tap('recipe-dish-pick-p2');
    await waitFor(() => expect(find('recipe-dish-error')).not.toBeNull());
    expect(find('recipe-dish-error')!.textContent).toBe('Il en faut au plus 20.');
    expect(find('recipe-dish-card')).not.toBeNull();

    fetchMock.mockResolvedValue(answer(204));
    tap('recipe-dish-pick-p3');
    await waitFor(() => expect(find('recipe-dish-done')).not.toBeNull());
    const sent = asked(fetchMock).at(-1)!;
    expect(`${sent.method} ${sent.url}`).toBe('POST http://api.test/v1/plats/p3/recipes');
    expect(sent.body).toEqual({ recipe_id: 'r1' });
    expect(find('recipe-dish-done')!.textContent).toBe('Elle fait partie du plat Late.');
    expect(find('recipe-dish-card')).toBeNull();
    expect(find('recipe-dish-p1')).not.toBeNull();
    expect(find('recipe-dish-p3')).not.toBeNull();
    expect(kept.has('changed.plats')).toBe(true);
  });

  it('says so when there is no other dish to add the recipe to', async () => {
    fetchMock.mockResolvedValue(answer(200, { ...soup, plats: [] }));
    render(<App />);
    await waitFor(() => expect(find('recipe-add-to-dish')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(200, { plats: [] }));
    tap('recipe-add-to-dish');
    await waitFor(() => expect(find('recipe-dish-none')).not.toBeNull());
    tap('recipe-dish-cancel');
    expect(find('recipe-dish-card')).toBeNull();
    expect(find('recipe-make-dish')).not.toBeNull();
  });

  it('offers no dish while the api cannot be reached, or of a recipe kept without them', async () => {
    fetchMock.mockResolvedValue(answer(200, soup));
    const first = render(<App />);
    await waitFor(() => expect(find('recipe-title')).not.toBeNull());
    expect(find('recipe-dishes')).toBeNull();
    first.unmount();

    kept.set('recipe.r1', JSON.stringify({ ...soup, plats: [] }));
    fetchMock.mockResolvedValue(answer(499));
    render(<App />);
    await waitFor(() => expect(find('recipe-error')).not.toBeNull());
    expect(find('recipe-title')!.textContent).toBe('Soup');
    expect(find('recipe-dishes')).toBeNull();
  });
});
