import { render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { open, show, store, local } = vi.hoisted(() => ({
  open: vi.fn(),
  show: vi.fn(),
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
vi.mock('sparkling-web-page', () => ({ open: show }));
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
import { waitingWrites } from '../../lib/waiting.js';
import { say } from '../../lib/writes.js';
import { Settings } from './Settings.js';

const alice: Session = {
  token: 'tok',
  expiresAt: 4_000_000_000,
  user: { id: 'u1', email: 'alice@example.com', name: 'Alice', role: 'user' },
};
const standing = { list: { servings: 4, meals: 7 } };
/** Unix seconds, now. */
const now = () => Math.floor(Date.now() / 1000);
/** The devices of the account, as the api says them: this one first. */
const signedInOn = () => ({
  sessions: [
    {
      id: 's1',
      app: 'imkitchen',
      system: 'Android',
      started_at: now() - 90_000,
      last_used_at: now(),
      current: true,
    },
    {
      id: 's2',
      app: 'Firefox',
      system: 'Linux',
      started_at: now() - 900_000,
      last_used_at: now() - 3 * 86_400 - 60,
      current: false,
    },
    {
      id: 's3',
      app: null,
      system: null,
      started_at: now() - 60,
      last_used_at: now() - 60,
      current: false,
    },
  ],
});

const fetchMock = vi.fn<typeof fetch>();

/** What was asked last. */
function last() {
  return asked(fetchMock).at(-1)!;
}

/**
 * The tab as it opens for `session`, once the api said its settings and
 * the devices it is signed in on.
 */
async function opened(session: Session = alice, settings: unknown = standing) {
  store.set('session', JSON.stringify(session));
  await loadSession();
  fetchMock.mockResolvedValueOnce(answer(200, settings));
  fetchMock.mockResolvedValueOnce(answer(200, signedInOn()));
  const rendered = render(<Settings session={session} />);
  await waitFor(() => expect(find('settings-list-save')).not.toBeNull());
  await waitFor(() => expect(find('settings-devices')).not.toBeNull());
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
  local.clear();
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
      list: { servings: 2, meals: 5 },
    });
    expect(asked(fetchMock)[0]!.url).toBe('http://api.test/v1/settings');
    expect(find('settings-servings')!.getAttribute('value')).toBe('2');
    expect(find('settings-meals')!.getAttribute('value')).toBe('5');
    expect(chosen(container)).toEqual(['settings-language-device']);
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
    await opened();
    type('settings-servings', '2');
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-list-save');
    await waitFor(() => expect(find('settings-list-done')).not.toBeNull());
    expect(last()).toMatchObject({
      method: 'PUT',
      url: 'http://api.test/v1/settings/list',
      body: { servings: 2, meals: 7 },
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

  it('leaves the language as it is when the api refuses it', async () => {
    await opened();
    fetchMock.mockResolvedValueOnce(refusal(503, 'write_not_taken', 'Try again in a moment.'));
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
    fetchMock.mockResolvedValueOnce(refusal(503, 'write_not_taken', 'Try again in a moment.'));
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
    // Only this device is left in the list.
    expect(find('settings-devices')!.querySelectorAll('.settings__device').length).toBe(1);
  });

  it('shows the devices the account is signed in on, this one first', async () => {
    await opened();
    expect(asked(fetchMock)[1]!.url).toBe('http://api.test/v1/account/sessions');
    const lines = [...find('settings-devices')!.querySelectorAll('.settings__device')].map((line) =>
      [...line.querySelectorAll('text')].map((text) => text.textContent)
    );
    expect(lines).toEqual([
      ['imkitchen · Android', 'This device'],
      ['Firefox · Linux', 'Last used about 3 days ago'],
      ['Unknown device', 'Used in the last day'],
    ]);
    // This device is signed out below, not from the list.
    expect(find('settings-device-end-0')).toBeNull();
    expect(find('settings-device-end-1')).not.toBeNull();
  });

  it('does without the devices when the api cannot say them', async () => {
    store.set('session', JSON.stringify(alice));
    await loadSession();
    fetchMock.mockResolvedValueOnce(answer(200, standing));
    fetchMock.mockRejectedValueOnce(new Error('offline'));
    render(<Settings session={alice} />);
    await waitFor(() => expect(find('settings-list-save')).not.toBeNull());
    expect(find('settings-devices')).toBeNull();
    expect(find('settings-sessions-end')).not.toBeNull();
  });

  it('signs one device out, which leaves the list', async () => {
    await opened();
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-device-end-1');
    await waitFor(() => expect(find('settings-device-done')).not.toBeNull());
    expect(last()).toMatchObject({
      method: 'DELETE',
      url: 'http://api.test/v1/account/sessions/s2',
    });
    expect(find('settings-devices')!.textContent).not.toContain('Firefox');
    expect(find('settings-devices')!.textContent).toContain('Unknown device');
    expect(currentSession()?.token).toBe('tok');
  });

  it('says so when a device cannot be signed out, and keeps it in the list', async () => {
    await opened();
    fetchMock.mockResolvedValueOnce(
      refusal(404, 'session_not_found', 'This device is not signed in to your account.')
    );
    tap('settings-device-end-1');
    await waitFor(() => expect(find('settings-device-error')).not.toBeNull());
    expect(find('settings-devices')!.textContent).toContain('Firefox');
  });

  it('deletes the account for who types its password, and forgets the session', async () => {
    await opened();
    type('settings-deletion-password', 'correct horse');
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-deletion-confirm');
    await waitFor(() => expect(currentSession()).toBeNull());
    expect(last()).toMatchObject({
      method: 'POST',
      url: 'http://api.test/v1/account/delete',
      body: { password: 'correct horse' },
    });
    expect(store.size).toBe(0);
  });

  it('keeps the account when its password is not the one', async () => {
    await opened();
    type('settings-deletion-password', 'not it');
    fetchMock.mockResolvedValueOnce(
      refusal(422, 'wrong_password', 'The current password is not correct.')
    );
    tap('settings-deletion-confirm');
    await waitFor(() => expect(find('settings-deletion-error')).not.toBeNull());
    expect(find('settings-deletion-error')!.textContent).toBe(
      'The current password is not correct.'
    );
    expect(currentSession()?.token).toBe('tok');
  });

  it('sends one command at a time', async () => {
    await opened();
    let answerList!: (response: Response) => void;
    fetchMock.mockReturnValueOnce(new Promise<Response>((resolve) => (answerList = resolve)));
    tap('settings-list-save');
    tap('settings-list-save');
    tap('settings-language-fr');
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(3));
    answerList(answer(204));
    await waitFor(() => expect(find('settings-list-done')).not.toBeNull());
    expect(fetchMock).toHaveBeenCalledTimes(3);
  });

  it('signs out of the device', async () => {
    await opened();
    fetchMock.mockResolvedValueOnce(answer(204));
    tap('settings-sign-out');
    await waitFor(() => expect(currentSession()).toBeNull());
    expect(last().url).toBe('http://api.test/v1/auth/sign-out');
    expect(store.size).toBe(0);
  });

  it('shows the help of www, in the language the app is read in, to read only', async () => {
    await opened();
    tap('settings-help');
    expect(show).toHaveBeenCalledTimes(1);
    expect(show.mock.calls[0]![0]).toMatchObject({
      url: 'http://www.test/en/help',
      doneLabel: '',
      cancelLabel: 'Back',
    });
  });

  it('shows the privacy policy and the terms of use of www, to read only', async () => {
    await opened();
    show.mockClear();
    tap('settings-privacy');
    tap('settings-terms');
    expect(show.mock.calls.map(([asked]) => asked)).toMatchObject([
      { url: 'http://www.test/en/privacy', doneLabel: '', cancelLabel: 'Back' },
      { url: 'http://www.test/en/terms', doneLabel: '', cancelLabel: 'Back' },
    ]);
  });

  it('pushes the about screen', async () => {
    await opened();
    tap('settings-about');
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=about.lynx.bundle');
  });

  it('sets how the list is generated without a connection, for the api to be told later', async () => {
    await opened();
    type('settings-servings', '2');
    fetchMock.mockResolvedValue(answer(499));
    tap('settings-list-save');
    await waitFor(() => expect(find('settings-list-done')).not.toBeNull());
    expect(find('settings-list-done')!.textContent).toBe(
      'Kept on this device. It will be sent once the connection is back.'
    );
    expect((await waitingWrites()).map((one) => one.write)).toEqual([
      { kind: 'settings.list', body: { servings: 2, meals: 7 } },
    ]);
  });

  it('shows the settings and the devices as the device keeps them while the api cannot be reached', async () => {
    const first = await opened();
    first.unmount();
    fetchMock.mockResolvedValue(answer(499));
    await say({
      kind: 'settings.list',
      body: { servings: 6, meals: 7 },
    });

    render(<Settings session={alice} />);
    await waitFor(() => expect(find('settings-list-save')).not.toBeNull());
    // As they were set since, the api told or not.
    expect(find('settings-servings')!.getAttribute('value')).toBe('6');
    expect(find('settings-meals')!.getAttribute('value')).toBe('7');
    expect(find('settings-devices')!.textContent).toContain('Firefox');
    expect(find('settings-unread')).toBeNull();
  });

  it('sets the language without a connection: read at once, the api told later', async () => {
    // What the device keeps is theirs since they signed in.
    local.set('kitchen.owner', JSON.stringify(alice.user.id));
    await opened();
    fetchMock.mockResolvedValue(answer(499));
    tap('settings-language-fr');
    await waitFor(() => expect(currentSession()?.language).toBe('fr'));
    await waitFor(() => expect(find('settings-language-done')).not.toBeNull());
    expect((await waitingWrites()).map((one) => one.write)).toEqual([
      { kind: 'settings.language', language: 'fr' },
    ]);
  });

  it('says that what cannot wait takes a connection', async () => {
    await opened();
    type('settings-name', 'Alice B.');
    fetchMock.mockResolvedValue(answer(499));
    tap('settings-name-save');
    await waitFor(() => expect(find('settings-name-error')).not.toBeNull());
    expect(find('settings-name-error')!.textContent).toContain('This takes a connection');
    expect(await waitingWrites()).toEqual([]);
  });
});
