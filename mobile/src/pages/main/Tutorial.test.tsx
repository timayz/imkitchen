import { useState } from '@lynx-js/react';
import { render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { open, store, local } = vi.hoisted(() => ({
  open: vi.fn(),
  store: new Map<string, string>(),
  local: new Map<string, string>(),
}));
vi.mock('sparkling-navigation', () => ({ open, close: vi.fn() }));
vi.mock('sparkling-storage', () => ({
  getItem: (asked: { key: string }, answer: (res: unknown) => void) =>
    answer({ code: 1, data: { data: local.get(asked.key) } }),
  setItem: (asked: { key: string; data: string }, answer: (res: unknown) => void) => {
    local.set(asked.key, asked.data);
    answer({ code: 1 });
  },
}));
vi.mock('../../lib/secure-store.js', () => ({
  secretGet: vi.fn(async (key: string) => store.get(key) ?? null),
  secretSet: vi.fn(async (key: string, value: string) => void store.set(key, value)),
  secretRemove: vi.fn(async (key: string) => void store.delete(key)),
}));

import { command } from '../../lib/api/client.js';
import { forgetSessionInMemory, loadSession } from '../../lib/session.js';
import { forgetTutorial, refreshTutorial } from '../../lib/tutorial.js';
import { waitingWrites } from '../../lib/waiting.js';
import { sendWrites } from '../../lib/writes.js';
import { answer, asked, find, refusal, tap } from '../../test/screen.js';
import type { TabKey } from './App.js';
import { Tutorial as Card, useTutorialWatch } from './Tutorial.js';

/** The card, with what the shell keeps for it. */
function Tutorial({ tab, onTab }: { tab: TabKey; onTab: (tab: TabKey) => void }) {
  const [all, setAll] = useState(false);
  useTutorialWatch(tab);
  return <Card tab={tab} onTab={onTab} all={all} onAll={setAll} />;
}

const STEPS = ['recipe', 'plat', 'settings', 'list', 'groceries'];

const fetchMock = vi.fn<typeof fetch>();
const onTab = vi.fn();

/** What the api keeps of the tutorial: the steps done, and whether it is skipped. */
let done: string[] = [];
let skipped = false;

/** An api that keeps the tutorial as its commands leave it. */
function api() {
  fetchMock.mockImplementation(async (url, init) => {
    const path = String(url).replace('http://api.test/v1/', '');
    if (path === 'tutorial/skip') skipped = true;
    if (path === 'tutorial/restart') {
      skipped = false;
      done = [];
    }
    if (init?.method && init.method !== 'GET') return answer(204);
    return answer(200, {
      steps: STEPS.map((step) => ({ step, completed: done.includes(step) })),
      skipped,
      completed: done.length === STEPS.length,
    });
  });
}

function reads(): number {
  return asked(fetchMock).filter((one) => one.url.endsWith('/v1/tutorial')).length;
}

/** The tutorial above the tab `tab`, once the api said where the user is. */
async function shown(tab: TabKey = 'recipes') {
  const rendered = render(<Tutorial tab={tab} onTab={onTab} />);
  await waitFor(() => expect(reads()).toBeGreaterThan(0));
  await waitFor(() => expect(find('tutorial')).not.toBeNull());
  return rendered;
}

beforeEach(async () => {
  open.mockReset();
  onTab.mockReset();
  done = [];
  skipped = false;
  store.clear();
  local.clear();
  forgetSessionInMemory();
  forgetTutorial();
  store.set(
    'session',
    JSON.stringify({
      token: 'tok',
      expiresAt: 4_000_000_000,
      user: { id: 'u1', email: 'alice@example.com', name: 'Alice', role: 'user' },
    })
  );
  await loadSession();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  api();
  lynx.__globalProps = { language: 'en-US', theme: 'light' };
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('tutorial', () => {
  it('starts a new user on the first step, with where it is done', async () => {
    await shown();
    expect(find('tutorial-at')!.textContent).toBe('Get started · Step 1 of 5');
    expect(find('tutorial-recipe')!.textContent).toContain('Write or import a recipe');
    expect(find('tutorial-plat')).toBeNull();

    tap('tutorial-recipe-write');
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=recipe-edit.lynx.bundle');
    tap('tutorial-recipe-import');
    expect(open.mock.calls[1]![0].scheme).toContain('bundle=recipe-import.lynx.bundle');
  });

  it('resumes at the step the user left it at, here or elsewhere', async () => {
    done = ['recipe', 'plat'];
    await shown();
    expect(find('tutorial-at')!.textContent).toBe('Get started · Step 3 of 5');
    tap('tutorial-settings-open');
    expect(onTab).toHaveBeenCalledWith('settings');
  });

  it('is at the first step left, whatever the order they were done in', async () => {
    done = ['recipe', 'list'];
    await shown();
    expect(find('tutorial-at')!.textContent).toBe('Get started · Step 2 of 5');
  });

  it('does not lead to the tab that is shown', async () => {
    done = ['recipe', 'plat', 'settings'];
    await shown('list');
    expect(find('tutorial-list')).not.toBeNull();
    expect(find('tutorial-list-open')).toBeNull();
    tap('tutorial-list-pick');
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=meal-pick.lynx.bundle');
  });

  it('shows every step when asked, those done marked, the others with where they are done', async () => {
    done = ['recipe'];
    const { container } = await shown();
    tap('tutorial-steps');
    expect(container.querySelectorAll('.tutorial__step').length).toBe(5);
    expect(container.querySelectorAll('.tutorial__badge--done').length).toBe(1);
    expect(find('tutorial-recipe')!.textContent).toContain('✓');
    expect(find('tutorial-recipe-write')).toBeNull();
    tap('tutorial-groceries-open');
    expect(onTab).toHaveBeenCalledWith('groceries');

    tap('tutorial-steps');
    expect(container.querySelectorAll('.tutorial__step').length).toBe(1);
  });

  it('moves on a moment after a command that does the step', async () => {
    await shown();
    vi.useFakeTimers();
    await command('PUT', ['settings', 'list'], {});
    done = ['recipe'];
    await vi.advanceTimersByTimeAsync(1500);
    vi.useRealTimers();
    await waitFor(() => expect(find('tutorial-at')!.textContent).toBe('Get started · Step 2 of 5'));
  });

  it('is read again when the tab changes', async () => {
    const { rerender } = await shown();
    done = ['recipe'];
    rerender(<Tutorial tab="dishes" onTab={onTab} />);
    await waitFor(() => expect(find('tutorial-at')!.textContent).toBe('Get started · Step 2 of 5'));
  });

  it('is skipped, on every device', async () => {
    await shown();
    tap('tutorial-skip');
    await waitFor(() => expect(find('tutorial')).toBeNull());
    expect(asked(fetchMock).at(-1)).toMatchObject({
      method: 'POST',
      url: 'http://api.test/v1/tutorial/skip',
    });
  });

  it('says so when it cannot be skipped, and stays', async () => {
    await shown();
    fetchMock.mockResolvedValueOnce(refusal(503, 'write_not_taken', 'Try again in a moment.'));
    tap('tutorial-skip');
    await waitFor(() => expect(find('tutorial-error')).not.toBeNull());
    expect(find('tutorial-error')!.textContent).toBe('Try again in a moment.');
    expect(find('tutorial-recipe')).not.toBeNull();
  });

  it('says every step is done, until it is closed', async () => {
    done = [...STEPS];
    await shown();
    expect(find('tutorial')!.textContent).toContain('You went through the tutorial');
    expect(find('tutorial-steps')).toBeNull();
    tap('tutorial-skip');
    await waitFor(() => expect(find('tutorial')).toBeNull());
  });

  it('shows nothing once it is skipped', async () => {
    skipped = true;
    render(<Tutorial tab="recipes" onTab={onTab} />);
    await waitFor(() => expect(reads()).toBe(1));
    expect(find('tutorial')).toBeNull();
  });

  it('shows nothing while the api cannot be reached', async () => {
    fetchMock.mockResolvedValue(answer(499));
    render(<Tutorial tab="recipes" onTab={onTab} />);
    await waitFor(() => expect(fetchMock).toHaveBeenCalled());
    expect(find('tutorial')).toBeNull();
  });

  it('shows the tutorial as the device keeps it while the api cannot be reached', async () => {
    done = ['recipe'];
    const first = await shown();
    first.unmount();

    fetchMock.mockResolvedValue(answer(499));
    render(<Tutorial tab="recipes" onTab={onTab} />);
    await waitFor(() => expect(find('tutorial')).not.toBeNull());
    expect(find('tutorial-at')!.textContent).toContain('Step 2 of 5');
  });

  it('is skipped without a connection, for the api to be told later', async () => {
    await shown();
    fetchMock.mockResolvedValue(answer(499));
    tap('tutorial-skip');
    await waitFor(() => expect(find('tutorial')).toBeNull());
    expect((await waitingWrites()).map((one) => one.write)).toEqual([{ kind: 'tutorial.skip' }]);

    // Read again before the api was told: still skipped.
    api();
    await refreshTutorial();
    expect(find('tutorial')).toBeNull();
    await sendWrites();
    expect(skipped).toBe(true);
    expect(await waitingWrites()).toEqual([]);
  });
});
