import { fireEvent, render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { open, show, store, local } = vi.hoisted(() => ({
  open: vi.fn(),
  show: vi.fn(),
  store: new Map<string, string>(),
  local: new Map<string, string>(),
}));
vi.mock('sparkling-navigation', () => ({ open, close: vi.fn() }));
vi.mock('sparkling-web-page', () => ({ open: show }));
vi.mock('sparkling-storage', () => ({
  getItem: (asked: { key: string }, answer: (res: unknown) => void) =>
    answer({ code: 1, data: { data: local.get(asked.key) } }),
  setItem: (asked: { key: string; data: string }, answer: (res: unknown) => void) => {
    local.set(asked.key, asked.data);
    answer({ code: 1 });
  },
}));
// The recipes are tested on their own (Recipes.test.tsx): here they list none.
vi.mock('./Recipes.js', () => ({
  Recipes: ({ above }: { above?: unknown }) => above ?? null,
}));
vi.mock('../../lib/secure-store.js', () => ({
  secretGet: vi.fn(async (key: string) => store.get(key) ?? null),
  secretSet: vi.fn(async (key: string, value: string) => void store.set(key, value)),
  secretRemove: vi.fn(async (key: string) => void store.delete(key)),
}));

import { setOffline } from '../../lib/api/reachability.js';
import { forgetShown } from '../../lib/lifecycle.js';
import { forgetSessionInMemory } from '../../lib/session.js';
import { forgetTutorial, onTutorialChange } from '../../lib/tutorial.js';
import { say } from '../../lib/writes.js';
import { App } from './App.js';

function answer(status: number, body = ''): Response {
  return { status, text: async () => body } as unknown as Response;
}

const alice = { id: 'u1', email: 'alice@example.com', name: 'Alice', role: 'user' };
const me = JSON.stringify({ expires_at: 4_000_000_000, user: alice });
const signedIn = JSON.stringify({ token: 'tok', expires_at: 4_000_000_000, user: alice });

const list = { servings: 4, meals: 7 };

// A user who did the first step on another device.
const tutorial = {
  steps: ['recipe', 'plat', 'settings', 'list', 'groceries'].map((step) => ({
    step,
    completed: step === 'recipe',
  })),
  skipped: false,
  completed: false,
};

const fetchMock = vi.fn<typeof fetch>();

/** The title of the tab that is shown: the others are kept, hidden. */
const TITLE = '.shell__tab:not(.shell__tab--away) .h1';

/** The api of a user whose settings say `language`, when they chose one. */
function api(language?: string) {
  fetchMock.mockImplementation(async (url) =>
    String(url).endsWith('/v1/settings')
      ? answer(200, JSON.stringify({ list, language }))
      : String(url).endsWith('/v1/tutorial')
        ? answer(200, JSON.stringify(tutorial))
        : String(url).endsWith('/v1/account/sessions')
          ? answer(200, JSON.stringify({ sessions: [] }))
          : String(url).endsWith('/v1/list')
            ? answer(200, JSON.stringify({ entries: [] }))
            : String(url).endsWith('/v1/plats')
              ? answer(200, JSON.stringify({ plats: [] }))
              : answer(200, me)
  );
}

function urls(): string[] {
  return fetchMock.mock.calls.map(([url]) => String(url));
}

function container() {
  return elementTree.root!;
}

function find(id: string) {
  return elementTree.root!.querySelector(`#${id}`);
}

function tap(id: string) {
  fireEvent.tap(find(id)!);
}

/**
 * What the host input says as the user types. The element goes by its
 * selector: `fireEvent` does not take the `<input>` jsdom makes of it.
 */
function type(id: string, value: string) {
  fireEvent(
    lynx.createSelectorQuery().select(`#${id}`) as unknown as Element,
    Object.assign(new Event('bindEvent:input'), { detail: { value } })
  );
}

function asked(call: number): { url: string; body: unknown } {
  const [url, init] = fetchMock.mock.calls[call]!;
  return { url: String(url), body: init!.body ? JSON.parse(String(init!.body)) : undefined };
}

/** The app as it starts on a device that keeps a session. */
async function signedInApp() {
  store.set('session', JSON.stringify({ token: 'tok', expiresAt: 4_000_000_000, user: alice }));
  const rendered = render(<App />);
  await waitFor(() => expect(find('tab-dishes')).not.toBeNull());
  return rendered;
}

beforeEach(() => {
  open.mockReset();
  store.clear();
  local.clear();
  forgetSessionInMemory();
  forgetTutorial();
  setOffline(false);
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  api();
  lynx.__globalProps = { language: 'en-US', theme: 'light' };
});

afterEach(() => vi.unstubAllGlobals());

describe('main, signed in', () => {
  it('opens on the kitchen', async () => {
    const { container } = await signedInApp();
    expect(container.querySelector(TITLE)!.textContent).toBe('In your kitchen');
    expect(container.querySelector('.tab__label--active')!.textContent).toBe('Kitchen');
  });

  it('opens on the tab the container was asked for', async () => {
    lynx.__globalProps = { language: 'en-US', queryItems: { tab: 'groceries' } };
    const { container } = await signedInApp();
    expect(container.querySelector(TITLE)!.textContent).toBe('Your groceries');
  });

  it('moves from one tab to another', async () => {
    const { container } = await signedInApp();
    tap('tab-list');
    expect(container.querySelector(TITLE)!.textContent).toBe('In your kitchen');
    expect(container.querySelector('.tab__label--active')!.textContent).toBe('Kitchen');
  });

  it('keeps a tab as it was left while another is shown, and asks the api nothing for it', async () => {
    const { container } = await signedInApp();
    tap('tab-list');
    await waitFor(() => expect(find('list-generate')).not.toBeNull());
    tap('list-generate');
    await waitFor(() => expect(find('list-generate-card')).not.toBeNull());
    const list = find('list-scroll');

    // Only the tabs that were shown are drawn.
    expect(find('shell-settings')).toBeNull();
    tap('tab-settings');
    expect(container.querySelector(TITLE)!.textContent).toBe('Settings');
    expect(find('shell-list')!.getAttribute('class')).toBe('shell__tab shell__tab--away');
    await waitFor(() => expect(find('settings-list-save')).not.toBeNull());

    fetchMock.mockClear();
    tap('tab-list');
    expect(container.querySelector(TITLE)!.textContent).toBe('In your kitchen');
    // The same one, where it was: nothing was read again to show it.
    expect(find('list-scroll')).toBe(list);
    expect(find('list-generate-card')).not.toBeNull();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(urls().filter((url) => url.endsWith('/v1/list'))).toEqual([]);
  });

  it('asks the api each thing once when it is back in front, whatever says so', async () => {
    await signedInApp();
    tap('tab-groceries');
    await waitFor(() => expect(urls()).toContain('http://api.test/v1/groceries'));
    await new Promise((resolve) => setTimeout(resolve, 20));

    fetchMock.mockClear();
    const emitter = lynx.getJSModule('GlobalEventEmitter');
    forgetShown();
    ['onEnterForeground', 'onShow', 'viewAppeared', 'onShow'].forEach((event) =>
      emitter.emit(event, [])
    );
    await waitFor(() => expect(urls()).toHaveLength(4));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(urls().sort()).toEqual([
      'http://api.test/v1/account',
      'http://api.test/v1/groceries',
      'http://api.test/v1/settings',
      'http://api.test/v1/tutorial',
    ]);
  });

  it('no longer reads a tutorial that is done as the tabs change', async () => {
    tutorial.steps.forEach((step) => (step.completed = true));
    tutorial.completed = true;
    await signedInApp();
    await waitFor(() => expect(find('tutorial')).not.toBeNull());
    fetchMock.mockClear();
    tap('tab-dishes');
    tap('tab-settings');
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(urls().filter((url) => url.endsWith('/v1/tutorial'))).toEqual([]);
    tutorial.steps.forEach((step) => (step.completed = step.step === 'recipe'));
    tutorial.completed = false;
  });

  it('speaks French on a French device', async () => {
    lynx.__globalProps = { language: 'fr-FR' };
    const { container } = await signedInApp();
    expect(container.querySelector(TITLE)!.textContent).toBe('Dans votre cuisine');
  });

  it('is dark when the system is', async () => {
    lynx.__globalProps = { language: 'en-US', theme: 'dark' };
    const { container } = await signedInApp();
    expect(container.querySelector('.theme--dark')).not.toBeNull();
  });

  it('pushes the about screen from the settings', async () => {
    await signedInApp();
    tap('tab-settings');
    tap('settings-about');
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=about.lynx.bundle');
  });

  it('asks the api whether the session still stands', async () => {
    await signedInApp();
    await waitFor(() => expect(fetchMock).toHaveBeenCalled());
    expect(urls()).toContain('http://api.test/v1/account');
  });

  it('shows the sign-in again once the api ended the session', async () => {
    fetchMock.mockResolvedValue(
      answer(401, '{"error":{"code":"signed_out","message":"Your session has ended."}}')
    );
    store.set('session', JSON.stringify({ token: 'tok', expiresAt: 4_000_000_000, user: alice }));
    render(<App />);
    await waitFor(() => expect(find('auth-submit')).not.toBeNull());
    expect(store.size).toBe(0);
  });

  it('stays signed in, and says so, while the api cannot be reached', async () => {
    fetchMock.mockResolvedValue(answer(499));
    await signedInApp();
    await waitFor(() => expect(find('offline')).not.toBeNull());
    expect(find('tab-dishes')).not.toBeNull();

    fetchMock.mockResolvedValue(answer(200, me));
    tap('offline-retry');
    await waitFor(() => expect(find('offline')).toBeNull());
  });

  it('sends the groceries checked without a connection once the api answers again, whatever the tab', async () => {
    local.set('groceries.waiting', JSON.stringify({ salt: { checked: true } }));
    fetchMock.mockResolvedValue(answer(499));
    await signedInApp();
    await waitFor(() => expect(find('offline')).not.toBeNull());

    const salt = { id: 'salt', name: 'salt', amounts: [{ id: 'salt' }], checked: false };
    fetchMock.mockImplementation(async (url) =>
      String(url).endsWith('/v1/groceries')
        ? answer(200, JSON.stringify({ items: [salt] }))
        : String(url).endsWith('/check')
          ? answer(204)
          : answer(200, me)
    );
    tap('offline-retry');
    await waitFor(() => expect(urls()).toContain('http://api.test/v1/groceries/items/salt/check'));
    await waitFor(() => expect(local.get('groceries.waiting')).toBe('{}'));
    expect(container().querySelector(TITLE)!.textContent).toBe('In your kitchen');
  });

  it('shows the step of the tutorial the user is at above every tab, and leads to where it is done', async () => {
    await signedInApp();
    await waitFor(() => expect(find('tutorial')).not.toBeNull());
    expect(find('tutorial-at')!.textContent).toBe('Get started · Step 2 of 5');
    tap('tutorial-plat-compose');
    expect(open.mock.calls[0]![0].scheme).toContain('bundle=dish-edit.lynx.bundle');

    tap('tutorial-steps');
    tap('tutorial-groceries-open');
    expect(container().querySelector(TITLE)!.textContent).toBe('Your groceries');
    expect(find('tutorial')).not.toBeNull();
    // Where the user already is.
    expect(find('tutorial-groceries-open')).toBeNull();
  });

  it('forgets the tutorial with the session', async () => {
    await signedInApp();
    await waitFor(() => expect(find('tutorial')).not.toBeNull());
    tap('tab-settings');
    await waitFor(() => expect(find('settings-list-save')).not.toBeNull());
    const heard = vi.fn();
    const stop = onTutorialChange(heard);
    fetchMock.mockResolvedValue(answer(204));
    tap('settings-sign-out');
    await waitFor(() => expect(find('auth-submit')).not.toBeNull());
    stop();
    // Whoever signs in next has their own.
    expect(heard).toHaveBeenLastCalledWith(null);
  });

  it('signs out from the settings', async () => {
    await signedInApp();
    tap('tab-settings');
    expect(find('settings-email')!.textContent).toBe('You sign in with alice@example.com.');
    await waitFor(() => expect(find('settings-list-save')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(204));
    tap('settings-sign-out');
    await waitFor(() => expect(find('auth-submit')).not.toBeNull());
    expect(urls()).toContain('http://api.test/v1/auth/sign-out');
    expect(store.size).toBe(0);
  });

  it('is read in the language the user chose, whatever the device speaks', async () => {
    api('fr');
    const { container } = await signedInApp();
    await waitFor(() =>
      expect(container.querySelector(TITLE)!.textContent).toBe('Dans votre cuisine')
    );
    expect(urls().sort()).toEqual([
      'http://api.test/v1/account',
      'http://api.test/v1/list',
      'http://api.test/v1/settings',
      'http://api.test/v1/tutorial',
    ]);
    // Kept with the session: the next start is in it from its first render.
    expect(JSON.parse(store.get('session')!).language).toBe('fr');
  });

  it('starts in the language kept from the last start, the api reached or not', async () => {
    fetchMock.mockResolvedValue(answer(499));
    store.set(
      'session',
      JSON.stringify({ token: 'tok', expiresAt: 4_000_000_000, user: alice, language: 'fr' })
    );
    const { container } = render(<App />);
    await waitFor(() => expect(find('tab-dishes')).not.toBeNull());
    expect(container.querySelector(TITLE)!.textContent).toBe('Dans votre cuisine');
  });

  it('goes back to the language of the device once the user chose none', async () => {
    store.set(
      'session',
      JSON.stringify({ token: 'tok', expiresAt: 4_000_000_000, user: alice, language: 'fr' })
    );
    const { container } = render(<App />);
    await waitFor(() =>
      expect(container.querySelector(TITLE)!.textContent).toBe('In your kitchen')
    );
    expect(JSON.parse(store.get('session')!).language).toBeUndefined();
  });

  it('turns to the language chosen in the settings at once, and opens screens in it', async () => {
    const { container } = await signedInApp();
    tap('tab-settings');
    await waitFor(() => expect(find('settings-list-save')).not.toBeNull());
    fetchMock.mockResolvedValue(answer(204));
    tap('settings-language-fr');
    await waitFor(() => expect(container.querySelector(TITLE)!.textContent).toBe('Réglages'));
    const [url, init] = fetchMock.mock.calls.at(-1)!;
    expect(String(url)).toBe('http://api.test/v1/settings/language');
    expect(JSON.parse(String(init!.body))).toEqual({ language: 'fr' });
    await waitFor(() => expect(find('settings-language-done')).not.toBeNull());
    expect(find('settings-language-done')!.textContent).toBe('Enregistré.');

    tap('settings-about');
    expect(open.mock.calls[0]![0].scheme).toContain('lang=fr');
  });

  it('asks for the language of a session just opened', async () => {
    api('fr');
    render(<App />);
    await waitFor(() => expect(find('auth-submit')).not.toBeNull());
    type('auth-email', 'root@example.com');
    type('auth-password', 'correct horse');
    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    tap('auth-submit');
    await waitFor(() => expect(find('tab-dishes')).not.toBeNull());
    await waitFor(() => expect(find('tab-dishes')!.textContent).toBe('Plats'));
  });

  it('says what waits for the connection, and sends it once the api answers again', async () => {
    fetchMock.mockResolvedValue(answer(499));
    store.set('session', JSON.stringify({ token: 'tok', expiresAt: 4_000_000_000, user: alice }));
    await say({ kind: 'list.remove', entry: 'e1' });
    await say({ kind: 'plat.delete', id: 'p1' });
    await signedInApp();
    await waitFor(() => expect(find('writes-waiting')).not.toBeNull());
    expect(find('writes-waiting')!.textContent).toBe(
      '2 changes will be sent once the connection is back.'
    );

    // The dish was deleted from another device meanwhile; the meal is refused.
    fetchMock.mockImplementation(async (url, init) => {
      if (init?.method !== 'DELETE') return answer(200, me);
      return String(url).endsWith('/v1/plats/p1')
        ? answer(
            404,
            JSON.stringify({ error: { code: 'plat_not_found', message: 'No such dish.' } })
          )
        : answer(409, JSON.stringify({ error: { code: 'conflict', message: 'Try again later.' } }));
    });
    tap('offline-retry');
    await waitFor(() => expect(find('writes-waiting')).toBeNull());
    expect(urls()).toContain('http://api.test/v1/list/entries/e1');
    expect(urls()).toContain('http://api.test/v1/plats/p1');
    // What the api refused is said, until it is read.
    const refused = container().querySelector('.refused')!;
    expect(refused.textContent).toContain(
      'A meal could not be taken off your list. Try again later.'
    );
    expect(container().querySelectorAll('.refused')).toHaveLength(1);
    fireEvent.tap(refused.querySelector('.refused__dismiss')!);
    await waitFor(() => expect(container().querySelector('.refused')).toBeNull());
  });
});

describe('main, signed out', () => {
  /** The api mails no other code so soon after one. */
  const RECENTLY =
    '{"error":{"code":"code_recently_sent","message":"A code was sent a moment ago. Wait before asking for another."}}';

  async function signedOutApp() {
    const rendered = render(<App />);
    await waitFor(() => expect(find('auth-submit')).not.toBeNull());
    return rendered;
  }

  it('shows the sign-in form and no tab', async () => {
    await signedOutApp();
    expect(find('auth-title')!.textContent).toBe('Sign in');
    expect(find('tab-dishes')).toBeNull();
    expect(find('auth-code')).toBeNull();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('shows the terms of use and the privacy policy of www from the form, before an account is made', async () => {
    render(<App />);
    await waitFor(() => expect(find('auth-submit')).not.toBeNull());
    show.mockClear();
    tap('auth-terms');
    tap('auth-privacy');
    expect(show.mock.calls.map(([asked]) => asked)).toMatchObject([
      { url: 'http://www.test/en/terms', doneLabel: '', cancelLabel: 'Back' },
      { url: 'http://www.test/en/privacy', doneLabel: '', cancelLabel: 'Back' },
    ]);
  });

  it('signs in with the address and the password, and opens the shell', async () => {
    await signedOutApp();
    type('auth-email', 'alice@example.com');
    type('auth-password', 'correct horse');

    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    tap('auth-submit');
    await waitFor(() => expect(find('tab-dishes')).not.toBeNull());
    // One step: no code was asked for.
    expect(asked(0)).toEqual({
      url: 'http://api.test/v1/auth/sign-in',
      body: { email: 'alice@example.com', password: 'correct horse' },
    });
    expect(JSON.parse(store.get('session')!).token).toBe('tok');
  });

  it('asks an administrator the code the api mails them, alone', async () => {
    await signedOutApp();
    type('auth-email', 'alice@example.com');
    type('auth-password', 'correct horse');
    fetchMock.mockResolvedValueOnce(answer(202, '{"status":"code_sent"}'));
    tap('auth-submit');
    await waitFor(() => expect(find('auth-code')).not.toBeNull());
    expect(find('auth-title')!.textContent).toBe('Sign in');
    expect(find('auth-email')).toBeNull();
    expect(find('auth-password')).toBeNull();

    type('auth-code', '123456');
    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    tap('auth-submit');
    await waitFor(() => expect(find('tab-dishes')).not.toBeNull());
    expect(asked(1)).toEqual({
      url: 'http://api.test/v1/auth/sign-in',
      body: { email: 'alice@example.com', password: 'correct horse', code: '123456' },
    });
  });

  /** The form that creates an account, filled and sent: a code was mailed. */
  async function registering() {
    const rendered = await signedOutApp();
    tap('auth-turn');
    expect(find('auth-title')!.textContent).toBe('Create an account');
    type('auth-email', 'alice@example.com');
    type('auth-password', 'correct horse');
    fetchMock.mockResolvedValueOnce(answer(202, '{"status":"code_sent"}'));
    tap('auth-submit');
    await waitFor(() => expect(find('auth-code')).not.toBeNull());
    return rendered;
  }

  it('creates an account from the other form, the code asked alone', async () => {
    await registering();
    expect(asked(0)).toEqual({
      url: 'http://api.test/v1/auth/register',
      body: { email: 'alice@example.com', password: 'correct horse' },
    });
    // The screen of the code: where it went, and nothing else of the form.
    expect(find('auth-code-sent')!.textContent).toBe(
      'A code was mailed to alice@example.com. Type it below.'
    );
    expect(find('auth-email')).toBeNull();
    expect(find('auth-password')).toBeNull();
    expect(find('auth-turn')).toBeNull();
    expect(find('auth-forgot')).toBeNull();

    type('auth-code', '123456');
    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    tap('auth-submit');
    await waitFor(() => expect(find('tab-dishes')).not.toBeNull());
    // What was typed before goes with the code.
    expect(asked(1).body).toEqual({
      email: 'alice@example.com',
      password: 'correct horse',
      code: '123456',
    });
    expect(JSON.parse(store.get('session')!).token).toBe('tok');
  });

  it('says what the api refuses, in the language it was asked in', async () => {
    lynx.__globalProps = { language: 'fr-FR' };
    await signedOutApp();
    type('auth-email', 'alice@example.com');
    type('auth-password', 'wrong');
    fetchMock.mockResolvedValueOnce(
      answer(
        401,
        '{"error":{"code":"invalid_credentials","message":"L’adresse e-mail ou le mot de passe est incorrect."}}'
      )
    );
    tap('auth-submit');
    await waitFor(() => expect(find('auth-error')).not.toBeNull());
    expect(find('auth-error')!.textContent).toBe(
      'L’adresse e-mail ou le mot de passe est incorrect.'
    );
    const [, init] = fetchMock.mock.calls[0]!;
    expect((init!.headers as Record<string, string>)['Accept-Language']).toBe('fr');
  });

  it('says what is wrong with a field under the field', async () => {
    const { container } = await signedOutApp();
    tap('auth-turn');
    type('auth-email', 'alice');
    type('auth-password', 'short');
    fetchMock.mockResolvedValueOnce(
      answer(
        422,
        JSON.stringify({
          error: {
            code: 'validation_failed',
            message: 'Some fields are not valid.',
            fields: [
              {
                field: 'email',
                code: 'invalid_email',
                message: 'This is not a valid e-mail address.',
              },
              {
                field: 'password',
                code: 'weak_password',
                message: 'The password must be between 8 and 128 characters.',
              },
            ],
          },
        })
      )
    );
    tap('auth-submit');
    await waitFor(() => expect(find('auth-error')).not.toBeNull());
    const refused = [...container.querySelectorAll('.field__error')].map((el) => el.textContent);
    expect(refused).toEqual([
      'This is not a valid e-mail address.',
      'The password must be between 8 and 128 characters.',
    ]);
  });

  it('asks for the code before sending the form again without it', async () => {
    const { container } = await registering();

    tap('auth-submit');
    await waitFor(() => expect(container.querySelector('.field__error')).not.toBeNull());
    expect(container.querySelector('.field__error')!.textContent).toBe(
      'Type the code you were mailed.'
    );
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it('asks the api for a new code', async () => {
    await registering();

    type('auth-code', '111111');
    fetchMock.mockResolvedValueOnce(answer(429, RECENTLY));
    tap('auth-resend');
    await waitFor(() => expect(find('auth-error')).not.toBeNull());
    expect(asked(1).body).toEqual({ email: 'alice@example.com', password: 'correct horse' });
    expect(find('auth-error')!.textContent).toBe(
      'A code was sent a moment ago. Wait before asking for another.'
    );
    // Still the screen of the code.
    expect(find('auth-code')).not.toBeNull();
    expect(find('auth-password')).toBeNull();
  });

  it('goes back from the code to correct the address, the password typed anew', async () => {
    await registering();

    tap('auth-correct');
    expect(find('auth-code')).toBeNull();
    expect(find('auth-email')).not.toBeNull();
    expect(find('auth-title')!.textContent).toBe('Create an account');
    type('auth-email', 'alice@example.org');
    fetchMock.mockResolvedValueOnce(answer(202, '{"status":"code_sent"}'));
    tap('auth-submit');
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(2));
    expect(asked(1).body).toEqual({ email: 'alice@example.org', password: '' });
  });

  it('shows the form again when the api refuses a field of it at the code', async () => {
    const { container } = await registering();

    type('auth-code', '123456');
    fetchMock.mockResolvedValueOnce(
      answer(
        422,
        JSON.stringify({
          error: {
            code: 'validation_failed',
            message: 'Some fields are not valid.',
            fields: [
              {
                field: 'email',
                code: 'invalid_email',
                message: 'This is not a valid e-mail address.',
              },
            ],
          },
        })
      )
    );
    tap('auth-submit');
    await waitFor(() => expect(find('auth-email')).not.toBeNull());
    expect(find('auth-code')).toBeNull();
    expect(container.querySelector('.field__error')!.textContent).toBe(
      'This is not a valid e-mail address.'
    );
  });

  it('sets a new password for who forgot theirs, and signs them in', async () => {
    await signedOutApp();
    type('auth-email', 'alice@example.com');
    type('auth-password', 'not the one');
    tap('auth-forgot');
    expect(find('auth-title')!.textContent).toBe('Forgotten password');
    // The address and the new password first, as an account is created.
    expect(find('auth-password')).not.toBeNull();
    expect(find('auth-forgot')).toBeNull();
    expect(find('auth-submit')!.textContent).toBe('Mail me a code');

    type('auth-password', 'a new password');
    fetchMock.mockResolvedValueOnce(answer(202, '{"status":"code_sent"}'));
    tap('auth-submit');
    await waitFor(() => expect(find('auth-code')).not.toBeNull());
    expect(asked(0)).toEqual({
      url: 'http://api.test/v1/auth/password-reset',
      body: { email: 'alice@example.com', password: 'a new password' },
    });
    expect(find('auth-code-sent')!.textContent).toBe(
      'If alice@example.com has an account, a code was mailed to it. Type it below.'
    );
    expect(find('auth-email')).toBeNull();
    expect(find('auth-password')).toBeNull();
    expect(find('auth-submit')!.textContent).toBe('Change my password');

    type('auth-code', '123456');
    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    tap('auth-submit');
    await waitFor(() => expect(find('tab-dishes')).not.toBeNull());
    expect(asked(1).body).toEqual({
      email: 'alice@example.com',
      password: 'a new password',
      code: '123456',
    });
    expect(JSON.parse(store.get('session')!).token).toBe('tok');
  });

  it('asks a new code for a forgotten password', async () => {
    await signedOutApp();
    tap('auth-forgot');
    type('auth-email', 'alice@example.com');
    type('auth-password', 'a new password');
    fetchMock.mockResolvedValueOnce(answer(202, '{"status":"code_sent"}'));
    tap('auth-submit');
    await waitFor(() => expect(find('auth-resend')).not.toBeNull());

    fetchMock.mockResolvedValueOnce(answer(202, '{"status":"code_sent"}'));
    tap('auth-resend');
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(2));
    expect(asked(1).body).toEqual({ email: 'alice@example.com', password: 'a new password' });
  });

  it('still asks for the code the api mailed a moment ago', async () => {
    await signedOutApp();
    tap('auth-forgot');
    type('auth-email', 'alice@example.com');
    type('auth-password', 'a new password');
    fetchMock.mockResolvedValueOnce(answer(429, RECENTLY));
    tap('auth-submit');
    await waitFor(() => expect(find('auth-error')).not.toBeNull());
    expect(find('auth-code')).not.toBeNull();
    expect(find('auth-password')).toBeNull();
  });

  it('goes back to signing in with an empty password', async () => {
    await signedOutApp();
    type('auth-email', 'alice@example.com');
    tap('auth-forgot');
    type('auth-password', 'a new password');

    tap('auth-turn');
    expect(find('auth-title')!.textContent).toBe('Sign in');
    expect(find('auth-code')).toBeNull();
    fetchMock.mockResolvedValueOnce(
      answer(401, '{"error":{"code":"invalid_credentials","message":"Not right."}}')
    );
    tap('auth-submit');
    await waitFor(() => expect(find('auth-error')).not.toBeNull());
    expect(asked(0)).toEqual({
      url: 'http://api.test/v1/auth/sign-in',
      body: { email: 'alice@example.com', password: '' },
    });
  });

  it('says the app is offline when the api cannot be reached', async () => {
    await signedOutApp();
    type('auth-email', 'alice@example.com');
    type('auth-password', 'correct horse');
    fetchMock.mockResolvedValueOnce(answer(499));
    tap('auth-submit');
    await waitFor(() => expect(find('auth-error')).not.toBeNull());
    // Signing in cannot wait for the api.
    expect(find('auth-error')!.textContent).toBe(
      'This takes a connection, and imkitchen cannot be reached. Try again once you are back online.'
    );
  });
});
