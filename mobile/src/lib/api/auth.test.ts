import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const store = vi.hoisted(() => new Map<string, string>());
vi.mock('../secure-store.js', () => ({
  secretGet: vi.fn(async (key: string) => store.get(key) ?? null),
  secretSet: vi.fn(async (key: string, value: string) => void store.set(key, value)),
  secretRemove: vi.fn(async (key: string) => void store.delete(key)),
}));

import { currentSession, forgetSessionInMemory, loadSession } from '../session.js';
import {
  changePassword,
  refreshSession,
  register,
  resetPassword,
  signIn,
  signOut,
  signOutEverywhereElse,
  updateProfile,
} from './auth.js';
import { setOffline } from './reachability.js';

function answer(status: number, body = ''): Response {
  return { status, text: async () => body } as unknown as Response;
}

const alice = { id: 'u1', email: 'alice@example.com', name: 'Alice', role: 'user' };
const signedIn = JSON.stringify({ token: 'tok', expires_at: 4_000_000_000, user: alice });

const fetchMock = vi.fn<typeof fetch>();

function sent(call = 0): { url: string; body: unknown; headers: Record<string, string> } {
  const [url, init] = fetchMock.mock.calls[call]!;
  return {
    url: String(url),
    body: init!.body ? JSON.parse(String(init!.body)) : undefined,
    headers: init!.headers as Record<string, string>,
  };
}

beforeEach(async () => {
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  store.clear();
  forgetSessionInMemory();
  setOffline(false);
  lynx.__globalProps = { language: 'en-US' };
  await loadSession();
});

afterEach(() => vi.unstubAllGlobals());

describe('signing in', () => {
  it('opens the session with the address and the password, and no code', async () => {
    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    const opening = await signIn({ email: ' alice@example.com ', password: 'correct horse' });
    expect(sent().url).toBe('http://api.test/v1/auth/sign-in');
    expect(sent().body).toEqual({ email: 'alice@example.com', password: 'correct horse' });
    expect(opening).toMatchObject({ status: 'signed_in', session: { token: 'tok' } });
    expect(currentSession()?.token).toBe('tok');
  });

  it('sends the code an administrator was mailed', async () => {
    fetchMock.mockResolvedValueOnce(answer(202, '{"status":"code_sent"}'));
    expect(await signIn({ email: 'alice@example.com', password: 'correct horse' })).toEqual({
      status: 'code_sent',
    });
    expect(currentSession()).toBeNull();

    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    await signIn({ email: 'alice@example.com', password: 'correct horse', code: ' 123456 ' });
    expect(sent(1).body).toEqual({
      email: 'alice@example.com',
      password: 'correct horse',
      code: '123456',
    });
  });

  it('registers on its own address, the code at the second step', async () => {
    fetchMock.mockResolvedValueOnce(answer(202, '{"status":"code_sent"}'));
    expect(await register({ email: ' alice@example.com ', password: 'correct horse' })).toEqual({
      status: 'code_sent',
    });
    expect(sent().url).toBe('http://api.test/v1/auth/register');
    expect(sent().body).toEqual({ email: 'alice@example.com', password: 'correct horse' });
    expect(currentSession()).toBeNull();

    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    const opening = await register({
      email: 'alice@example.com',
      password: 'correct horse',
      code: ' 123456 ',
    });
    expect(sent(1).body).toEqual({
      email: 'alice@example.com',
      password: 'correct horse',
      code: '123456',
    });
    expect(opening).toMatchObject({ status: 'signed_in', session: { token: 'tok' } });
  });

  it('keeps the session for the next start of the app', async () => {
    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    await signIn({ email: 'root@example.com', password: 'root test password' });
    forgetSessionInMemory();
    expect(await loadSession()).toEqual({ token: 'tok', expiresAt: 4_000_000_000, user: alice });
  });

  it('signs nobody in when the api refuses', async () => {
    fetchMock.mockResolvedValueOnce(
      answer(
        422,
        '{"error":{"code":"invalid_credentials","message":"The address or the password is not right."}}'
      )
    );
    await expect(
      signIn({ email: 'alice@example.com', password: 'not the one' })
    ).rejects.toMatchObject({
      code: 'invalid_credentials',
      message: 'The address or the password is not right.',
    });
    expect(currentSession()).toBeNull();
  });
});

describe('a forgotten password', () => {
  it('asks for the code with the address and the new password, then sets it', async () => {
    fetchMock.mockResolvedValueOnce(answer(202, '{"status":"code_sent"}'));
    expect(
      await resetPassword({ email: ' alice@example.com ', password: 'a new password' })
    ).toEqual({ status: 'code_sent' });
    expect(sent().url).toBe('http://api.test/v1/auth/password-reset');
    // The password goes at once: the api says what it does not take of it
    // before it mails a code.
    expect(sent().body).toEqual({ email: 'alice@example.com', password: 'a new password' });
    expect(currentSession()).toBeNull();

    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    const opening = await resetPassword({
      email: 'alice@example.com',
      password: 'a new password',
      code: ' 123456 ',
    });
    expect(sent(1).body).toEqual({
      email: 'alice@example.com',
      password: 'a new password',
      code: '123456',
    });
    expect(opening).toMatchObject({ status: 'signed_in', session: { token: 'tok' } });
    expect(currentSession()?.token).toBe('tok');
  });
});

describe('signing out', () => {
  beforeEach(async () => {
    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    await signIn({ email: 'alice@example.com', password: 'correct horse' });
    fetchMock.mockClear();
  });

  it('ends the session at the api and on the device', async () => {
    fetchMock.mockResolvedValueOnce(answer(204));
    await signOut();
    expect(sent().url).toBe('http://api.test/v1/auth/sign-out');
    expect(sent().headers.Authorization).toBe('Bearer tok');
    expect(currentSession()).toBeNull();
    expect(store.size).toBe(0);
  });

  it('signs out of the device even when the api cannot be told', async () => {
    fetchMock.mockResolvedValueOnce(answer(499));
    await signOut();
    expect(currentSession()).toBeNull();
    expect(store.size).toBe(0);
  });
});

describe('refreshing', () => {
  beforeEach(async () => {
    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    await signIn({ email: 'alice@example.com', password: 'correct horse' });
    fetchMock.mockClear();
  });

  it('keeps what the api now says of the user and of the session', async () => {
    fetchMock.mockResolvedValueOnce(
      answer(
        200,
        JSON.stringify({ expires_at: 4_100_000_000, user: { ...alice, name: 'Alice B.' } })
      )
    );
    await refreshSession();
    forgetSessionInMemory();
    expect(await loadSession()).toMatchObject({
      token: 'tok',
      expiresAt: 4_100_000_000,
      user: { name: 'Alice B.' },
    });
  });

  it('signs out when the api ended the session', async () => {
    fetchMock.mockResolvedValueOnce(
      answer(401, '{"error":{"code":"signed_out","message":"Your session has ended."}}')
    );
    await refreshSession();
    expect(currentSession()).toBeNull();
  });

  it('stays signed in while the api cannot be reached', async () => {
    fetchMock.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    await refreshSession();
    expect(currentSession()?.token).toBe('tok');
  });

  it('does not bring back a session signed out meanwhile', async () => {
    let answerAccount!: (response: Response) => void;
    fetchMock.mockReturnValueOnce(new Promise<Response>((resolve) => (answerAccount = resolve)));
    const refreshing = refreshSession();
    fetchMock.mockResolvedValueOnce(answer(204));
    await signOut();
    answerAccount(answer(200, JSON.stringify({ expires_at: 4_100_000_000, user: alice })));
    await refreshing;
    expect(currentSession()).toBeNull();
    expect(store.size).toBe(0);
  });

  it('keeps the language the settings say, and drops it once they say none', async () => {
    const account = JSON.stringify({ expires_at: 4_000_000_000, user: alice });
    const list = { servings: 4, meals: 7 };
    fetchMock.mockResolvedValueOnce(answer(200, account));
    fetchMock.mockResolvedValueOnce(answer(200, JSON.stringify({ list, language: 'fr' })));
    await refreshSession();
    expect(sent(1).url).toBe('http://api.test/v1/settings');
    expect(currentSession()?.language).toBe('fr');
    // The api words what it refuses in it from now on.
    expect(sent(1).headers['Accept-Language']).toBe('en');

    // Settings that cannot be read leave it as it is.
    fetchMock.mockResolvedValueOnce(answer(200, account));
    fetchMock.mockResolvedValueOnce(answer(499));
    await refreshSession();
    expect(currentSession()?.language).toBe('fr');
    expect(sent(2).headers['Accept-Language']).toBe('fr');

    fetchMock.mockResolvedValueOnce(answer(200, account));
    fetchMock.mockResolvedValueOnce(answer(200, JSON.stringify({ list })));
    await refreshSession();
    expect(currentSession()?.language).toBeUndefined();
    forgetSessionInMemory();
    expect((await loadSession())?.language).toBeUndefined();
  });

  it('takes a language the app does not speak for none', async () => {
    fetchMock.mockResolvedValueOnce(
      answer(200, JSON.stringify({ expires_at: 4_000_000_000, user: alice }))
    );
    fetchMock.mockResolvedValueOnce(answer(200, JSON.stringify({ language: 'de' })));
    await refreshSession();
    expect(currentSession()?.language).toBeUndefined();
  });
});

describe('the account', () => {
  beforeEach(async () => {
    fetchMock.mockResolvedValueOnce(answer(201, signedIn));
    await signIn({ email: 'alice@example.com', password: 'correct horse' });
    fetchMock.mockClear();
  });

  it('sets the name at the api and in the session kept on the device', async () => {
    fetchMock.mockResolvedValueOnce(answer(204));
    await updateProfile(' Alice B. ');
    expect(sent()).toMatchObject({
      url: 'http://api.test/v1/account/profile',
      body: { name: ' Alice B. ' },
    });
    forgetSessionInMemory();
    expect((await loadSession())?.user.name).toBe('Alice B.');
  });

  it('leaves the name as it is when the api refuses the new one', async () => {
    fetchMock.mockResolvedValueOnce(
      answer(422, '{"error":{"code":"validation_failed","message":"Some fields are not valid."}}')
    );
    await expect(updateProfile('')).rejects.toMatchObject({ code: 'validation_failed' });
    expect(currentSession()?.user.name).toBe('Alice');
  });

  it('changes the password with the current one', async () => {
    fetchMock.mockResolvedValueOnce(answer(204));
    await changePassword('correct horse', 'battery staple');
    expect(sent()).toMatchObject({
      url: 'http://api.test/v1/account/password',
      body: { current_password: 'correct horse', password: 'battery staple' },
    });
    expect(currentSession()?.token).toBe('tok');
  });

  it('ends the other sessions and keeps this one', async () => {
    fetchMock.mockResolvedValueOnce(answer(204));
    await signOutEverywhereElse();
    expect(sent().url).toBe('http://api.test/v1/account/sign-out-everywhere');
    expect(fetchMock.mock.calls[0]![1]!.method).toBe('POST');
    expect(currentSession()?.token).toBe('tok');
  });
});
