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

const api = vi.hoisted(() => ({
  getTutorial: vi.fn(),
  skipTutorial: vi.fn(async () => {}),
  restartTutorial: vi.fn(async () => {}),
}));
vi.mock('./api/tutorial.js', () => ({
  STEPS: ['recipe', 'plat', 'settings', 'list', 'groceries'],
  ...api,
}));

import type { Step, Tutorial } from './api/tutorial.js';
import {
  currentStep,
  followTutorial,
  forgetTutorial,
  onTutorialChange,
  refreshTutorial,
  restart,
  skip,
  tutorialShown,
  watchTutorial,
} from './tutorial.js';

const STEPS: Step[] = ['recipe', 'plat', 'settings', 'list', 'groceries'];

/** The tutorial of a user who did `done`. */
function tutorial(done: Step[] = [], skipped = false): Tutorial {
  return {
    steps: STEPS.map((step) => ({ step, completed: done.includes(step) })),
    skipped,
    completed: done.length === STEPS.length,
  };
}

let held: Tutorial | null = null;
let stop = () => {};

beforeEach(() => {
  store.clear();
  vi.useFakeTimers();
  api.getTutorial.mockReset();
  api.skipTutorial.mockClear();
  api.restartTutorial.mockClear();
  forgetTutorial();
  held = null;
  stop = onTutorialChange((now) => (held = now));
});

afterEach(() => {
  stop();
  vi.useRealTimers();
});

describe('the step the user is at', () => {
  it('is the first one they did not do', () => {
    expect(currentStep(tutorial())).toBe('recipe');
    expect(currentStep(tutorial(['recipe', 'settings']))).toBe('plat');
  });

  it('is none once every step is done, or the tutorial skipped', () => {
    expect(currentStep(tutorial(STEPS))).toBeUndefined();
    expect(currentStep(tutorial(['recipe'], true))).toBeUndefined();
  });
});

describe('the tutorial held', () => {
  it('is what the api last said', async () => {
    api.getTutorial.mockResolvedValue(tutorial(['recipe']));
    await refreshTutorial();
    expect(held).toEqual(tutorial(['recipe']));
  });

  it('stays as it was while the api cannot be reached', async () => {
    api.getTutorial.mockResolvedValue(tutorial(['recipe']));
    await refreshTutorial();
    api.getTutorial.mockRejectedValue(new Error('offline'));
    await refreshTutorial();
    expect(held).toEqual(tutorial(['recipe']));
  });

  it('is read again a moment after a command, for the api to have noted the step', async () => {
    api.getTutorial.mockResolvedValue(tutorial());
    await refreshTutorial();

    api.getTutorial.mockResolvedValue(tutorial(['recipe']));
    followTutorial();
    expect(api.getTutorial).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1500);
    expect(held).toEqual(tutorial(['recipe']));
    // It moved: once is enough.
    await vi.advanceTimersByTimeAsync(5000);
    expect(api.getTutorial).toHaveBeenCalledTimes(2);
  });

  it('is read once more when the api is late, and no more', async () => {
    api.getTutorial.mockResolvedValue(tutorial());
    await refreshTutorial();
    followTutorial();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(api.getTutorial).toHaveBeenCalledTimes(3);
  });

  it('is not read after a command once it is skipped or done', async () => {
    api.getTutorial.mockResolvedValue(tutorial(['recipe'], true));
    await refreshTutorial();
    followTutorial();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(api.getTutorial).toHaveBeenCalledTimes(1);
  });

  it('is read once when the container is back in front', async () => {
    api.getTutorial.mockResolvedValue(tutorial());
    await refreshTutorial();
    await watchTutorial();

    await tutorialShown();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(api.getTutorial).toHaveBeenCalledTimes(2);
  });

  it('waits for the api to have noted the step a screen pushed on top just did', async () => {
    api.getTutorial.mockResolvedValue(tutorial());
    await refreshTutorial();
    await watchTutorial();

    // A recipe written half a second ago, the step the user is at.
    store.set('changed.recipes', String(Date.now() - 500));
    api.getTutorial.mockResolvedValue(tutorial(['recipe']));
    await tutorialShown();
    expect(api.getTutorial).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1000);
    expect(held).toEqual(tutorial(['recipe']));
    await vi.advanceTimersByTimeAsync(10_000);
    expect(api.getTutorial).toHaveBeenCalledTimes(2);

    // A dish composed long ago: the api has noted it, it is asked now.
    store.set('changed.plats', String(Date.now() - 60_000));
    api.getTutorial.mockResolvedValue(tutorial(['recipe', 'plat']));
    await tutorialShown();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(api.getTutorial).toHaveBeenCalledTimes(3);
  });

  it('is read once all the same when what was written is not what the step asks for', async () => {
    api.getTutorial.mockResolvedValue(tutorial(['recipe']));
    await refreshTutorial();
    await watchTutorial();
    store.set('changed.recipes', String(Date.now()));
    await tutorialShown();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(api.getTutorial).toHaveBeenCalledTimes(2);
  });

  it('is left alone once it is over, until it was read long ago', async () => {
    api.getTutorial.mockResolvedValue(tutorial(STEPS));
    await refreshTutorial();
    await watchTutorial();
    await tutorialShown();
    expect(api.getTutorial).toHaveBeenCalledTimes(1);

    // Started over on another device meanwhile.
    await vi.advanceTimersByTimeAsync(61_000);
    api.getTutorial.mockResolvedValue(tutorial());
    await tutorialShown();
    expect(held).toEqual(tutorial());
  });

  it('is skipped at the api, the steps done staying done', async () => {
    api.getTutorial.mockResolvedValue(tutorial(['recipe']));
    await refreshTutorial();
    await skip();
    expect(api.skipTutorial).toHaveBeenCalledTimes(1);
    expect(held).toEqual(tutorial(['recipe'], true));
  });

  it('is started over at the api: no step is done, and it is not skipped', async () => {
    api.getTutorial.mockResolvedValue(tutorial(['recipe'], true));
    await refreshTutorial();
    await restart();
    expect(api.restartTutorial).toHaveBeenCalledTimes(1);
    expect(held).toEqual(tutorial());
  });

  it('stays as it is when the api refuses', async () => {
    api.getTutorial.mockResolvedValue(tutorial(['recipe']));
    await refreshTutorial();
    api.skipTutorial.mockRejectedValueOnce(new Error('refused'));
    await expect(skip()).rejects.toThrow('refused');
    expect(held).toEqual(tutorial(['recipe']));
  });

  it('drops an answer that comes after it was skipped', async () => {
    api.getTutorial.mockResolvedValue(tutorial(['recipe']));
    await refreshTutorial();
    let late: (read: Tutorial) => void = () => {};
    api.getTutorial.mockReturnValue(new Promise<Tutorial>((resolve) => (late = resolve)));
    const reading = refreshTutorial();
    await skip();
    late(tutorial(['recipe']));
    await reading;
    expect(held?.skipped).toBe(true);
  });

  it('is forgotten with whoever it was of', async () => {
    api.getTutorial.mockResolvedValue(tutorial(['recipe']));
    await refreshTutorial();
    followTutorial();
    forgetTutorial();
    expect(held).toBeNull();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(api.getTutorial).toHaveBeenCalledTimes(1);
  });
});
