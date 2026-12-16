import { act, render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { open, close, kept, schedule, cancel, allow, setEnabled } = vi.hoisted(() => ({
  open: vi.fn(),
  close: vi.fn(),
  kept: new Map<string, string>(),
  schedule: vi.fn(),
  cancel: vi.fn(),
  allow: vi.fn(),
  setEnabled: vi.fn(),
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
vi.mock('sparkling-timer-alarm', () => ({ schedule, cancel, allow }));
vi.mock('sparkling-keep-awake', () => ({ setEnabled }));
vi.mock('../../lib/secure-store.js', () => ({
  secretGet: vi.fn(async () => null),
  secretSet: vi.fn(async () => {}),
  secretRemove: vi.fn(async () => {}),
}));

import { forgetSessionInMemory } from '../../lib/session.js';
import { answer, asked, comeBack, find, refusal, tap } from '../../test/screen.js';
import { App } from './App.js';

const soup = {
  id: 'r1',
  title: 'Soup',
  ingredients: [{ name: 'water', quantity: 1.5, unit: 'l' }, { name: 'salt' }],
  instructions: [
    { text: 'Boil.', timer_minutes: 10, ingredients: [0] },
    { text: 'Season.', ingredients: [1] },
    { text: 'Serve.' },
  ],
  prep_minutes: 5,
  cook_minutes: 0,
  servings: 2,
  created_at: 1,
  updated_at: 2,
};

/** What the Lynx `fetch` answers when the api cannot be reached. */
const unreachable = () => answer(499);

const fetchMock = vi.fn<typeof fetch>();

/** Where the device says the user is in the recipe. */
function left() {
  const cooking = kept.get('cooking.r1');
  return cooking ? JSON.parse(cooking) : null;
}

function text(id: string) {
  return find(id)?.textContent ?? null;
}

beforeEach(() => {
  [open, close, schedule, cancel, allow, setEnabled].forEach((mock) => mock.mockReset());
  kept.clear();
  forgetSessionInMemory();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  fetchMock.mockResolvedValue(answer(200, soup));
  lynx.__globalProps = { language: 'en-US', pageQuery: { id: 'r1' } };
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('cook', () => {
  it('shows a step at a time, with the ingredients, from the first to the last', async () => {
    const { container } = render(<App />);
    await waitFor(() => expect(find('cook-step')).not.toBeNull());
    expect(text('cook-title')).toBe('Soup');
    expect(text('cook-progress')).toBe('Step 1 of 3');
    expect(text('cook-step')).toBe('Boil.');
    const texts = (selector: string) =>
      [...container.querySelectorAll(selector)].map((row) =>
        [...row.querySelectorAll('text')].map((one) => one.textContent)
      );
    expect(texts('.cook__ingredient')).toEqual([
      ['1.5 l', 'water'],
      ['', 'salt'],
    ]);
    // The step with how much it takes of what it names, and how far along.
    expect(texts('#cook-uses .uses__chip')).toEqual([['1.5 l', 'water']]);
    const lit = () => container.querySelectorAll('#cook-marks .meter__mark--on').length;
    expect(container.querySelectorAll('#cook-marks .meter__mark')).toHaveLength(3);
    expect(lit()).toBe(1);
    // There is no step before the first.
    tap('cook-previous');
    expect(text('cook-progress')).toBe('Step 1 of 3');

    tap('cook-next');
    expect(text('cook-step')).toBe('Season.');
    expect(texts('#cook-uses .uses__chip')).toEqual([['salt']]);
    expect(lit()).toBe(2);
    tap('cook-next');
    expect(text('cook-progress')).toBe('Step 3 of 3');
    expect(find('cook-next')).toBeNull();
    tap('cook-previous');
    expect(text('cook-step')).toBe('Season.');
    tap('cook-next');

    await waitFor(() => expect(left()).toEqual({ step: 2, timers: {}, title: 'Soup', steps: 3 }));
    tap('cook-finish');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    // Finished: nothing is kept of it.
    expect(left()).toBeNull();
    expect(JSON.parse(kept.get('cooking.ids')!)).toEqual([]);
    // The api was asked for the recipe, and told nothing.
    expect(asked(fetchMock).map((one) => [one.method, one.url])).toEqual([
      ['GET', 'http://api.test/v1/recipes/r1'],
    ]);
  });

  it('shows the picture of a step while it is the one being made', async () => {
    const image = {
      small: { url: '/v1/images/400/s.webp', width: 400, height: 300 },
      large: { url: '/v1/images/1200/s.webp', width: 1200, height: 900 },
    };
    const seasoned = { ...soup.instructions[1]!, image, image_id: 'use-1' };
    const steps = [soup.instructions[0]!, seasoned, soup.instructions[2]!];
    fetchMock.mockResolvedValue(answer(200, { ...soup, instructions: steps }));
    render(<App />);
    await waitFor(() => expect(find('cook-step')).not.toBeNull());
    expect(find('cook-step-image')).toBeNull();
    tap('cook-next');
    expect(find('cook-step-image')!.getAttribute('src')).toBe(
      'http://api.test/v1/images/1200/s.webp'
    );
    tap('cook-next');
    expect(find('cook-step-image')).toBeNull();
  });

  it('shows what the recipe is written for when it is cooked from its own page', async () => {
    render(<App />);
    await waitFor(() => expect(find('cook-step')).not.toBeNull());
    expect(text('cook-servings')).toBe('Serves 2');
    await waitFor(() => expect(left()).not.toBeNull());
    expect(left().servings).toBeUndefined();
  });

  it('shows the quantities of the servings of the meal it is cooked from', async () => {
    lynx.__globalProps = { language: 'en-US', pageQuery: { id: 'r1', servings: '4' } };
    const { container } = render(<App />);
    await waitFor(() => expect(find('cook-step')).not.toBeNull());
    const texts = (selector: string) =>
      [...container.querySelectorAll(selector)].map((row) =>
        [...row.querySelectorAll('text')].map((one) => one.textContent)
      );
    expect(text('cook-servings')).toBe('Serves 4');
    expect(texts('.cook__ingredient')).toEqual([
      ['3 l', 'water'],
      ['', 'salt'],
    ]);
    expect(texts('#cook-uses .uses__chip')).toEqual([['3 l', 'water']]);
    // Kept with the cooking: it is come back to for as many.
    await waitFor(() => expect(left()?.servings).toBe(4));
  });

  it('comes back to a cooking for as many as it was started for', async () => {
    kept.set(
      'cooking.r1',
      JSON.stringify({ step: 0, timers: {}, title: 'Soup', steps: 3, servings: 3 })
    );
    kept.set('cooking.ids', JSON.stringify(['r1']));
    const { container } = render(<App />);
    await waitFor(() => expect(find('cook-step')).not.toBeNull());
    // A recipe for 2 is made twice for 3: whole recipes, as they were bought.
    expect(text('cook-servings')).toBe('Serves 4');
    expect(container.querySelector('.cook__amount')!.textContent).toBe('3 l');
  });

  it('cooks the recipe once, as it is written, for fewer than it feeds', async () => {
    lynx.__globalProps = { language: 'en-US', pageQuery: { id: 'r1', servings: '1' } };
    const { container } = render(<App />);
    await waitFor(() => expect(find('cook-step')).not.toBeNull());
    expect(text('cook-servings')).toBe('Serves 2');
    expect(container.querySelector('.cook__amount')!.textContent).toBe('1.5 l');
  });

  it('goes by the recipe when the address says no sound servings', async () => {
    lynx.__globalProps = { language: 'en-US', pageQuery: { id: 'r1', servings: '0' } };
    const { container } = render(<App />);
    await waitFor(() => expect(find('cook-step')).not.toBeNull());
    expect(text('cook-servings')).toBe('Serves 2');
    expect(container.querySelector('.cook__amount')!.textContent).toBe('1.5 l');
  });

  it('keeps the screen on while it is shown', async () => {
    const { unmount } = render(<App />);
    await waitFor(() => expect(find('cook-step')).not.toBeNull());
    expect(setEnabled.mock.calls.map(([asked]) => asked)).toEqual([{ enabled: true }]);
    unmount();
    expect(setEnabled.mock.calls.map(([asked]) => asked)).toEqual([
      { enabled: true },
      { enabled: false },
    ]);
  });

  it('comes back to the step the user left, and to its running timer', async () => {
    vi.useFakeTimers({ toFake: ['Date'], now: 1_000_000 });
    kept.set(
      'cooking.r1',
      JSON.stringify({ step: 0, timers: { 0: 1_000_000 + 95_000 }, title: 'Soup', steps: 3 })
    );
    kept.set('cooking.ids', JSON.stringify(['r1']));
    render(<App />);
    await waitFor(() => expect(find('cook-timer-clock')).not.toBeNull());
    expect(text('cook-progress')).toBe('Step 1 of 3');
    expect(text('cook-timer-clock')).toBe('01:35');
    // The phone may have restarted since: the system is asked again.
    expect(schedule.mock.calls.map(([alarm]) => alarm)).toEqual([
      { id: 'cooking:r1:0', at: 1_095_000, title: 'Soup', body: 'Step 1: time is up.' },
    ]);
  });

  it('has the system ring the timer of a step, and counts what is left of it', async () => {
    vi.useFakeTimers({ toFake: ['Date'], now: 1_000_000 });
    render(<App />);
    await waitFor(() => expect(find('cook-timer-start')).not.toBeNull());
    expect(find('cook-timer-start')!.getAttribute('accessibility-label')).toBe(
      'Start the timer · 10 min'
    );
    tap('cook-timer-start');
    expect(schedule.mock.calls.map(([alarm]) => alarm)).toEqual([
      { id: 'cooking:r1:0', at: 1_600_000, title: 'Soup', body: 'Step 1: time is up.' },
    ]);
    expect(text('cook-timer-clock')).toBe('10:00');
    await waitFor(() => expect(left()?.timers).toEqual({ 0: 1_600_000 }));

    vi.setSystemTime(1_061_000);
    await waitFor(() => expect(text('cook-timer-clock')).toBe('08:59'));

    // On another step, the timer still runs, and leads back to its step.
    tap('cook-next');
    expect(find('cook-timer')).toBeNull();
    expect(text('cook-timer-0')).toBe('Step 1 · 08:59');
    tap('cook-timer-0');
    expect(text('cook-progress')).toBe('Step 1 of 3');

    // At its time the system rings: the alarm is left alone.
    // The countdown stood still meanwhile: it is counted again once in front.
    vi.setSystemTime(1_700_000);
    act(() => comeBack());
    expect(text('cook-timer-rung')).toBe('Time is up');
    expect(cancel).not.toHaveBeenCalled();

    // Silenced by the user.
    tap('cook-timer-dismiss');
    expect(cancel.mock.calls.map(([asked]) => asked)).toEqual([{ id: 'cooking:r1:0' }]);
    expect(find('cook-timer-start')).not.toBeNull();
    await waitFor(() => expect(left()?.timers).toEqual({}));
  });

  it('says that a timer may ring late, until the system is told to let the app ring on time', async () => {
    vi.useFakeTimers({ toFake: ['Date'], now: 1_000_000 });
    // Android 14 and later, alarms not allowed: the ring is set, not exact.
    let exact = false;
    schedule.mockImplementation((_alarm: unknown, said: (res: unknown) => void) =>
      said({ code: 1, msg: 'ok', scheduled: true, exact, notifications: true })
    );
    render(<App />);
    await waitFor(() => expect(find('cook-timer-start')).not.toBeNull());
    expect(find('cook-timer-late')).toBeNull();
    tap('cook-timer-start');
    await waitFor(() => expect(find('cook-timer-late')).not.toBeNull());
    expect(text('cook-timer-late')).toContain('may ring a few minutes late');

    // The way to the setting of the system.
    tap('cook-timer-allow');
    expect(allow).toHaveBeenCalledTimes(1);

    // Back from it, allowed: the ring is set again, on time, and nothing is said.
    exact = true;
    act(() => comeBack());
    await waitFor(() => expect(find('cook-timer-late')).toBeNull());
    expect(schedule.mock.calls.map(([alarm]) => alarm)).toEqual([
      { id: 'cooking:r1:0', at: 1_600_000, title: 'Soup', body: 'Step 1: time is up.' },
      { id: 'cooking:r1:0', at: 1_600_000, title: 'Soup', body: 'Step 1: time is up.' },
    ]);
    expect(find('cook-timer-clock')).not.toBeNull();
  });

  it('says nothing of a ring the host could not set, or set on time', async () => {
    schedule.mockImplementation((_alarm: unknown, said: (res: unknown) => void) =>
      said({ code: -2, msg: 'no method', scheduled: false, exact: false, notifications: false })
    );
    render(<App />);
    await waitFor(() => expect(find('cook-timer-start')).not.toBeNull());
    tap('cook-timer-start');
    await waitFor(() => expect(find('cook-timer-clock')).not.toBeNull());
    expect(find('cook-timer-late')).toBeNull();
  });

  it('stops a running timer when the user says so', async () => {
    render(<App />);
    await waitFor(() => expect(find('cook-timer-start')).not.toBeNull());
    tap('cook-timer-start');
    tap('cook-timer-stop');
    expect(cancel.mock.calls.map(([asked]) => asked)).toEqual([{ id: 'cooking:r1:0' }]);
    expect(find('cook-timer')).toBeNull();
    expect(find('cook-timer-start')).not.toBeNull();
  });

  it('keeps the cooking when the screen is closed, and forgets it when it is stopped', async () => {
    render(<App />);
    await waitFor(() => expect(find('cook-timer-start')).not.toBeNull());
    tap('cook-timer-start');
    tap('cook-next');
    await waitFor(() => expect(left()?.step).toBe(1));
    tap('cook-back');
    expect(close).toHaveBeenCalledOnce();
    expect(left()?.step).toBe(1);
    expect(cancel).not.toHaveBeenCalled();

    tap('cook-stop');
    await waitFor(() => expect(close).toHaveBeenCalledTimes(2));
    expect(left()).toBeNull();
    expect(cancel.mock.calls.map(([asked]) => asked)).toEqual([{ id: 'cooking:r1:0' }]);
  });

  it('cooks a recipe the device has read without a connection', async () => {
    kept.set('recipe.r1', JSON.stringify(soup));
    fetchMock.mockResolvedValue(unreachable());
    render(<App />);
    await waitFor(() => expect(find('cook-step')).not.toBeNull());
    await waitFor(() => expect(asked(fetchMock)).toHaveLength(1));
    expect(find('cook-error')).toBeNull();
    tap('cook-next');
    tap('cook-next');
    expect(text('cook-step')).toBe('Serve.');
    tap('cook-finish');
    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    // Nothing was sent, and nothing waits to be.
    expect(asked(fetchMock).map((one) => one.method)).toEqual(['GET']);
  });

  it('says so when the recipe was never read and the api cannot be reached', async () => {
    fetchMock.mockResolvedValue(unreachable());
    render(<App />);
    await waitFor(() => expect(find('cook-error')).not.toBeNull());
    expect(find('cook-step')).toBeNull();
    expect(left()).toBeNull();
    fetchMock.mockResolvedValue(answer(200, soup));
    tap('cook-retry');
    await waitFor(() => expect(text('cook-step')).toBe('Boil.'));
  });

  it('keeps the recipe it read, and follows the one the api has', async () => {
    kept.set('recipe.r1', JSON.stringify(soup));
    kept.set('cooking.r1', JSON.stringify({ step: 2, timers: {}, title: 'Soup', steps: 3 }));
    // Rewritten since, with a step less.
    const rewritten = { ...soup, title: 'Hot soup', instructions: soup.instructions.slice(0, 2) };
    fetchMock.mockResolvedValue(answer(200, rewritten));
    render(<App />);
    await waitFor(() => expect(text('cook-title')).toBe('Hot soup'));
    expect(text('cook-progress')).toBe('Step 2 of 2');
    await waitFor(() => expect(JSON.parse(kept.get('recipe.r1')!).title).toBe('Hot soup'));
    await waitFor(() =>
      expect(left()).toEqual({ step: 1, timers: {}, title: 'Hot soup', steps: 2 })
    );
  });

  it('cooks nothing of a recipe that no longer exists', async () => {
    kept.set('recipe.r1', JSON.stringify(soup));
    kept.set('recipes.kept', JSON.stringify(['r1']));
    kept.set('cooking.r1', JSON.stringify({ step: 1, timers: { 0: 5 }, title: 'Soup', steps: 3 }));
    kept.set('cooking.ids', JSON.stringify(['r1']));
    fetchMock.mockResolvedValue(refusal(404, 'recipe_not_found', 'This recipe does not exist.'));
    render(<App />);
    await waitFor(() => expect(text('cook-error')).toBe('This recipe does not exist.'));
    expect(find('cook-step')).toBeNull();
    expect(find('cook-next')).toBeNull();
    await waitFor(() => expect(kept.get('recipe.r1')).toBe(''));
    expect(left()).toBeNull();
    expect(cancel).toHaveBeenCalledOnce();
  });

  it('says so of a recipe without a step', async () => {
    fetchMock.mockResolvedValue(answer(200, { ...soup, instructions: [] }));
    render(<App />);
    await waitFor(() => expect(find('cook-no-step')).not.toBeNull());
    expect(find('cook-next')).toBeNull();
    expect(find('cook-ingredients')).not.toBeNull();
    expect(left()).toBeNull();
  });
});
