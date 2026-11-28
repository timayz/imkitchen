import { render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { open, store } = vi.hoisted(() => ({ open: vi.fn(), store: new Map<string, string>() }));
vi.mock('sparkling-navigation', () => ({ open, close: vi.fn() }));
vi.mock('../../lib/secure-store.js', () => ({
  secretGet: vi.fn(async (key: string) => store.get(key) ?? null),
  secretSet: vi.fn(async (key: string, value: string) => void store.set(key, value)),
  secretRemove: vi.fn(async (key: string) => void store.delete(key)),
}));

import {
  type Session,
  currentSession,
  forgetSessionInMemory,
  loadSession,
} from '../../lib/session.js';
import { answer, asked, find, refusal, tap, type } from '../../test/screen.js';
import { forgetTutorial, refreshTutorial } from '../../lib/tutorial.js';
import { Settings } from './Settings.js';

const alice: Session = {
  token: 'tok',
  expiresAt: 4_000_000_000,
  user: { id: 'u1', email: 'alice@example.com', name: 'Alice', role: 'user' },
};
const standing = { list: { servings: 4, meals: 7, sources: 'plats_and_recipes' } };

const fetchMock = vi.fn<typeof fetch>();

/** What was asked last. */
function last() {
  return asked(fetchMock).at(-1)!;
}

/** The tab as it opens for `session`, once the api said its settings. */
async function opened(session: Session = alice, settings: unknown = standing) {
  store.set('session', JSON.stringify(session));
  await loadSession();
  fetchMock.mockResolvedValueOnce(answer(200, settings));
  const rendered = render(<Settings session={session} />);
  await waitFor(() => expect(find('settings-list-save')).not.toBeNull());
  return rendered;
}

/** The tutorial of a user who did `done` steps, as the api says it. */
function tutorial(done: number, skipped = false) {
  return {
    steps: ['recipe', 'plat', 'settings', 'list', 'groceries'].map((step, index) => ({
      step,
      completed: index < done,
    })),
    skipped,
    completed: done === 5,
  };
}

/** The tab as it opens once the shell has read `said`, the tutorial of the user. */
async function openedAt(said: unknown) {
  store.set('session', JSON.stringify(alice));
  await loadSession();
  fetchMock.mockResolvedValueOnce(answer(200, said));
  await refreshTutorial();
  return opened();
}

function off(id: string): boolean {
  return find(id)!.getAttribute('class')!.includes('button--disabled');
}

/** The lines marked as the ones chosen. */
function chosen(container: Element): string[] {
  return [...container.querySelectorAll('.row')]
    .filter((row) => row.querySelector('.settings__chosen') !== null)
    .map((row) => row.getAttribute('id') ?? '');
}

beforeEach(() => {
  open.mockReset();
  store.clear();
  forgetSessionInMemory();
  forgetTutorial();
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  lynx.__globalProps = { language: 'en-US', theme: 'light' };
});

afterEach(() => vi.unstubAllGlobals());

describe('settings', () => {
  it('shows the settings as the api says them, and who is signed in', async () => {
    const { container } = await opened(alice, {
      list: { servings: 2, meals: 5, sources: 'recipes' },
    });
    expect(asked(fetchMock)[0]!.url).toBe('http://api.test/v1/settings');
    expect(find('settings-servings')!.getAttribute('value')).toBe('2');
    expect(find('settings-meals')!.getAttribute('value')).toBe('5');
    expect(chosen(container)).toEqual(['settings-sources-recipes', 'settings-language-device']);
    expect(find('settings-email')!.textContent).toBe('You sign in with alice@example.com.');
    expect(find('settings-name')!.getAttribute('value')).toBe('Alice');
  });

  it('says so when the settings cannot be read, and reads them again when asked', async () => {
    store.set('session', JSON.stringify(alice));
    await loadSession();
    fetchMock.mockResolvedValueOnce(answer(499));
    render(<Settings session={alice} />);
    await waitFor(() => expect(find('settings-unread')).not.toBeNull());
    expect(find('settings-list-save')).toBeNull();
    // The account is the session's: it needs no answer.
    expect(find('settings-name')).not.toBeNull();

    fetchMock.mockResolvedValueOnce(answer(200, standing));
    tap('settings-retry');
    await waitFor(() => expect(find('settings-list-save')).not.toBeNull());
    expect(find('settings-unread')).toBeNull();
  });

  it('sets how the list is generated, as a whole', async () => {
    const { container } = await opened();
    type('settings-servings', '2');
    tap('settings-sources-plats');
    expect(chosen(container)).toContain('settings-sources-plats');
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-list-save');
    await waitFor(() => expect(find('settings-list-done')).not.toBeNull());
    expect(last()).toMatchObject({
      method: 'PUT',
      url: 'http://api.test/v1/settings/list',
      body: { servings: 2, meals: 7, sources: 'plats' },
    });
    expect(last().headers.Authorization).toBe('Bearer tok');
  });

  it('says what the api refuses of the list under the field', async () => {
    await opened();
    type('settings-meals', '99');
    fetchMock.mockResolvedValueOnce(
      refusal(422, 'validation_failed', 'Some fields are not valid.', [
        { field: 'meals', code: 'range', message: 'This must be between 1 and 31.' },
      ])
    );
    tap('settings-list-save');
    await waitFor(() => expect(find('settings-list-error')).not.toBeNull());
    expect(find('settings-list-error')!.textContent).toBe('Some fields are not valid.');
    expect(elementTree.root!.querySelector('.field__error')!.textContent).toBe(
      'This must be between 1 and 31.'
    );
    expect(find('settings-list-done')).toBeNull();
  });

  it('sets the language, kept with the session for the app to be read in it', async () => {
    await opened();
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-language-fr');
    await waitFor(() => expect(find('settings-language-done')).not.toBeNull());
    expect(last()).toMatchObject({
      method: 'PUT',
      url: 'http://api.test/v1/settings/language',
      body: { language: 'fr' },
    });
    expect(currentSession()?.language).toBe('fr');
    expect(JSON.parse(store.get('session')!).language).toBe('fr');
  });

  it('goes back to the language of the device', async () => {
    const french = { ...alice, language: 'fr' as const };
    const { container } = await opened(french, { ...standing, language: 'fr' });
    expect(chosen(container)).toContain('settings-language-fr');
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-language-device');
    await waitFor(() => expect(find('settings-language-done')).not.toBeNull());
    expect(last().body).toEqual({});
    expect(currentSession()?.language).toBeUndefined();
  });

  it('keeps the language set on another device since the app started', async () => {
    await opened(alice, { ...standing, language: 'fr' });
    await waitFor(() => expect(currentSession()?.language).toBe('fr'));
  });

  it('leaves the language as it is when the api cannot be reached', async () => {
    await opened();
    fetchMock.mockResolvedValueOnce(answer(499));
    tap('settings-language-fr');
    await waitFor(() => expect(find('settings-language-error')).not.toBeNull());
    expect(currentSession()?.language).toBeUndefined();
  });

  it('says nothing of the tutorial until the api said where the user is', async () => {
    await opened();
    expect(find('settings-tutorial-state')).toBeNull();
    expect(find('settings-tutorial-skip')).toBeNull();
  });

  it('says the step of the tutorial the user is at, and skips it', async () => {
    await openedAt(tutorial(1));
    expect(find('settings-tutorial-state')!.textContent).toBe('You are at step 2 of 5.');
    expect(off('settings-tutorial-skip')).toBe(false);
    expect(off('settings-tutorial-restart')).toBe(false);

    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-tutorial-skip');
    await waitFor(() =>
      expect(find('settings-tutorial-state')!.textContent).toBe('You skipped the tutorial.')
    );
    expect(last()).toMatchObject({ method: 'POST', url: 'http://api.test/v1/tutorial/skip' });
    expect(off('settings-tutorial-skip')).toBe(true);
    expect(off('settings-tutorial-restart')).toBe(false);
  });

  it('starts a skipped tutorial over', async () => {
    await openedAt(tutorial(2, true));
    expect(find('settings-tutorial-state')!.textContent).toBe('You skipped the tutorial.');

    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-tutorial-restart');
    await waitFor(() =>
      expect(find('settings-tutorial-state')!.textContent).toBe('You are at step 1 of 5.')
    );
    expect(last()).toMatchObject({ method: 'POST', url: 'http://api.test/v1/tutorial/restart' });
    // Nothing is done yet: there is nothing to start over.
    expect(off('settings-tutorial-restart')).toBe(true);
  });

  it('starts over a tutorial the user went through', async () => {
    await openedAt(tutorial(5));
    expect(find('settings-tutorial-state')!.textContent).toBe(
      'You went through every step of the tutorial.'
    );
    expect(off('settings-tutorial-skip')).toBe(true);
    expect(off('settings-tutorial-restart')).toBe(false);
  });

  it('says so when the tutorial cannot be skipped, and leaves it as it is', async () => {
    await openedAt(tutorial(0));
    expect(off('settings-tutorial-restart')).toBe(true);
    fetchMock.mockResolvedValueOnce(answer(499));
    tap('settings-tutorial-skip');
    await waitFor(() => expect(find('settings-tutorial-error')).not.toBeNull());
    expect(find('settings-tutorial-state')!.textContent).toBe('You are at step 1 of 5.');
  });

  it('sets the name the account shows', async () => {
    await opened();
    type('settings-name', 'Alice B.');
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-name-save');
    await waitFor(() => expect(find('settings-name-done')).not.toBeNull());
    expect(last()).toMatchObject({
      method: 'PUT',
      url: 'http://api.test/v1/account/profile',
      body: { name: 'Alice B.' },
    });
    expect(currentSession()?.user.name).toBe('Alice B.');
  });

  it('changes the password, and empties its fields', async () => {
    await opened();
    type('settings-current-password', 'correct horse');
    type('settings-new-password', 'battery staple');
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-password-save');
    await waitFor(() => expect(find('settings-password-done')).not.toBeNull());
    expect(find('settings-password-done')!.textContent).toBe('The password is changed.');
    expect(last()).toMatchObject({
      method: 'PUT',
      url: 'http://api.test/v1/account/password',
      body: { current_password: 'correct horse', password: 'battery staple' },
    });

    // Nothing of the two is sent again.
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-password-save');
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(3));
    expect(last().body).toEqual({ current_password: '', password: '' });
  });

  it('says so when the current password is not the one, and stays signed in', async () => {
    await opened();
    type('settings-current-password', 'not it');
    type('settings-new-password', 'battery staple');
    fetchMock.mockResolvedValueOnce(
      refusal(422, 'wrong_password', 'The current password is not correct.')
    );
    tap('settings-password-save');
    await waitFor(() => expect(find('settings-password-error')).not.toBeNull());
    expect(find('settings-password-error')!.textContent).toBe(
      'The current password is not correct.'
    );
    expect(currentSession()?.token).toBe('tok');
  });

  it('signs the account out everywhere else', async () => {
    await opened();
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-sessions-end');
    await waitFor(() => expect(find('settings-sessions-done')).not.toBeNull());
    expect(last()).toMatchObject({
      method: 'POST',
      url: 'http://api.test/v1/account/sign-out-everywhere',
    });
    expect(currentSession()?.token).toBe('tok');
  });

  it('sends one command at a time', async () => {
    await opened();
    let answerList!: (response: Response) => void;
    fetchMock.mockReturnValueOnce(new Promise<Response>((resolve) => (answerList = resolve)));
    tap('settings-list-save');
    tap('settings-list-save');
    tap('settings-language-fr');
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(2));
    answerList(answer(204));
    await waitFor(() => expect(find('settings-list-done')).not.toBeNull());
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it('signs out of the device', async () => {
    await opened();
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-sign-out');
    await waitFor(() => expect(currentSession()).toBeNull());
    expect(last().url).toBe('http://api.test/v1/auth/sign-out');
    expect(store.size).toBe(0);
  });

  it('pushes the about screen', async () => {
    await opened();
    tap('settings-about');
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=about.lynx.bundle');
  });
});
