import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const store = vi.hoisted(() => new Map<string, string>());
vi.mock('../secure-store.js', () => ({
  secretGet: vi.fn(async (key: string) => store.get(key) ?? null),
  secretSet: vi.fn(async (key: string, value: string) => void store.set(key, value)),
  secretRemove: vi.fn(async (key: string) => void store.delete(key)),
}));

import { currentSession, forgetSessionInMemory, saveSession } from '../session.js';
import {
  ApiError,
  NetworkError,
  at,
  command,
  create,
  errorMessage,
  fieldMessage,
  read,
  request,
  upload,
} from './client.js';
import { isOffline, setOffline } from './reachability.js';

function answer(status: number, body = ''): Response {
  return { status, text: async () => body } as unknown as Response;
}

const fetchMock = vi.fn<typeof fetch>();

function sent(): { url: string; init: RequestInit; headers: Record<string, string> } {
  const [url, init] = fetchMock.mock.calls[0]!;
  return { url: String(url), init: init!, headers: init!.headers as Record<string, string> };
}

beforeEach(async () => {
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockReset();
  store.clear();
  forgetSessionInMemory();
  setOffline(false);
  lynx.__globalProps = { language: 'fr-FR', os: 'android', osVersion: '16' };
  await saveSession({
    token: 'tok',
    expiresAt: 4_000_000_000,
    user: { id: 'u1', email: 'alice@example.com', name: 'Alice', role: 'user' },
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe('at', () => {
  it('writes an id as one segment whatever it holds', () => {
    expect(at('recipes', 'a/b c', 'image')).toBe('/v1/recipes/a%2Fb%20c/image');
  });
});

describe('request', () => {
  it('asks the api with the token, in the language of the device', async () => {
    fetchMock.mockResolvedValue(answer(200, '{"name":"Tarte"}'));
    expect(await read(['recipes', 'r1'])).toEqual({ name: 'Tarte' });
    const { url, init, headers } = sent();
    expect(url).toBe('http://api.test/v1/recipes/r1');
    expect(init.method).toBe('GET');
    expect(headers.Authorization).toBe('Bearer tok');
    expect(headers['Accept-Language']).toBe('fr');
    expect(headers['User-Agent']).toBe('imkitchen-mobile/test (Android 16)');
  });

  it('asks a list for what is typed after its address', async () => {
    fetchMock.mockResolvedValue(answer(200, '{"recipes":[]}'));
    await read(['recipes'], { q: 'crème brûlée', limit: 20, after: undefined });
    expect(sent().url).toBe('http://api.test/v1/recipes?q=cr%C3%A8me%20br%C3%BBl%C3%A9e&limit=20');
  });

  it('sends a command as JSON and takes a 204 for done', async () => {
    fetchMock.mockResolvedValue(answer(204));
    await expect(
      command('PUT', ['account', 'profile'], { name: 'Alice' })
    ).resolves.toBeUndefined();
    const { init, headers } = sent();
    expect(init.method).toBe('PUT');
    expect(init.body).toBe('{"name":"Alice"}');
    expect(headers['Content-Type']).toBe('application/json');
  });

  it('answers what a command created', async () => {
    fetchMock.mockResolvedValue(answer(201, '{"id":"r1"}'));
    expect(await create<{ id: string }>(['recipes'], { name: 'Tarte' })).toEqual({ id: 'r1' });
    expect(sent().init.method).toBe('POST');
  });

  it('sends a picture as it is, with its own type', async () => {
    fetchMock.mockResolvedValue(answer(204));
    const bytes = new Uint8Array([0xff, 0xd8, 0xff]).buffer;
    await upload(['recipes', 'r1', 'image'], bytes, 'image/jpeg');
    const { url, init, headers } = sent();
    expect(url).toBe('http://api.test/v1/recipes/r1/image');
    expect(init.method).toBe('PUT');
    expect(init.body).toBe(bytes);
    expect(headers['Content-Type']).toBe('image/jpeg');
    expect(headers.Authorization).toBe('Bearer tok');
  });

  it('leaves the token out of what is asked by nobody', async () => {
    fetchMock.mockResolvedValue(answer(202, '{"status":"code_sent"}'));
    const answered = await request(at('auth', 'sign-in'), {
      method: 'POST',
      body: {},
      anonymous: true,
    });
    expect(answered).toEqual({ status: 202, body: { status: 'code_sent' } });
    expect(sent().headers.Authorization).toBeUndefined();
  });

  it('rejects with the refusal as the api words it', async () => {
    fetchMock.mockResolvedValue(
      answer(
        422,
        JSON.stringify({
          error: {
            code: 'validation_failed',
            message: 'Certains champs ne sont pas valides.',
            fields: [
              { field: 'name', code: 'too_long', message: 'Trop long.', params: { max: 255 } },
            ],
          },
        })
      )
    );
    const err = await command('PUT', ['account', 'profile'], { name: 'x' }).catch(
      (e: unknown) => e
    );
    expect(err).toBeInstanceOf(ApiError);
    expect(err).toMatchObject({ status: 422, code: 'validation_failed' });
    expect(errorMessage(err)).toBe('Certains champs ne sont pas valides.');
    expect(fieldMessage(err, 'name')).toBe('Trop long.');
    expect(fieldMessage(err, 'email')).toBeUndefined();
    expect(isOffline()).toBe(false);
  });

  it('forgets a session the api no longer knows', async () => {
    fetchMock.mockResolvedValue(
      answer(401, '{"error":{"code":"signed_out","message":"Votre session a pris fin."}}')
    );
    await expect(read(['account'])).rejects.toMatchObject({ status: 401, code: 'signed_out' });
    expect(currentSession()).toBeNull();
    expect(store.size).toBe(0);
  });

  it('keeps the session when a sign-in is refused', async () => {
    fetchMock.mockResolvedValue(
      answer(
        401,
        '{"error":{"code":"invalid_credentials","message":"Adresse ou mot de passe incorrect."}}'
      )
    );
    await expect(
      request(at('auth', 'sign-in'), { method: 'POST', body: {}, anonymous: true })
    ).rejects.toMatchObject({ code: 'invalid_credentials' });
    expect(currentSession()?.token).toBe('tok');
  });

  it('says the app is offline when the api cannot be reached', async () => {
    fetchMock.mockRejectedValue(new TypeError('Failed to fetch'));
    const err = await read(['account']).catch((e: unknown) => e);
    expect(err).toBeInstanceOf(NetworkError);
    expect(isOffline()).toBe(true);
    expect(errorMessage(err)).toBe(
      'imkitchen est injoignable. Vérifiez votre connexion et réessayez.'
    );
    expect(currentSession()?.token).toBe('tok');
  });

  it('takes the status Lynx answers for an unreachable host as one', async () => {
    fetchMock.mockResolvedValue(answer(499));
    await expect(read(['account'])).rejects.toBeInstanceOf(NetworkError);
    expect(isOffline()).toBe(true);
  });

  it('is online again as soon as the api answers', async () => {
    setOffline(true);
    fetchMock.mockResolvedValue(answer(200, '{}'));
    await read(['account']);
    expect(isOffline()).toBe(false);
  });

  it('gives the api up after a while', async () => {
    vi.useFakeTimers();
    fetchMock.mockReturnValue(new Promise(() => {}));
    const pending = request(at('account'), { timeoutMs: 1000 }).catch((e: unknown) => e);
    await vi.advanceTimersByTimeAsync(1001);
    expect(await pending).toBeInstanceOf(NetworkError);
    expect(isOffline()).toBe(true);
  });

  it('does not take the page of a proxy for a refusal of the api', async () => {
    fetchMock.mockResolvedValue(answer(502, '<html>Bad Gateway</html>'));
    const err = await read(['account']).catch((e: unknown) => e);
    expect(err).toBeInstanceOf(NetworkError);
    lynx.__globalProps = { language: 'en-US' };
    expect(errorMessage(new Error('anything else'))).toBe(
      'This is not possible right now. Try again in a moment.'
    );
  });
});
