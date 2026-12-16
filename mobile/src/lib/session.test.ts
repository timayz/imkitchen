import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const store = vi.hoisted(() => new Map<string, string>());
vi.mock('./secure-store.js', () => ({
  secretGet: vi.fn(async (key: string) => store.get(key) ?? null),
  secretSet: vi.fn(async (key: string, value: string) => void store.set(key, value)),
  secretRemove: vi.fn(async (key: string) => void store.delete(key)),
}));

import { secretGet } from './secure-store.js';
import {
  type Session,
  clearSession,
  currentSession,
  forgetSessionInMemory,
  loadSession,
  onSessionChange,
  reloadSession,
  saveSession,
} from './session.js';

const alice: Session = {
  token: 'tok',
  expiresAt: 4_000_000_000,
  user: { id: 'u1', email: 'alice@example.com', name: 'Alice', role: 'user' },
};

beforeEach(() => {
  store.clear();
  forgetSessionInMemory();
  vi.mocked(secretGet).mockClear();
});

afterEach(() => vi.useRealTimers());

describe('session', () => {
  it('is nobody on a device that keeps none', async () => {
    expect(await loadSession()).toBeNull();
    expect(currentSession()).toBeNull();
  });

  it('is found again by a bundle that starts after it was kept', async () => {
    await saveSession(alice);
    forgetSessionInMemory();
    expect(await loadSession()).toEqual(alice);
    expect(currentSession()).toEqual(alice);
  });

  it('reads the store once per bundle', async () => {
    await saveSession(alice);
    forgetSessionInMemory();
    await loadSession();
    await loadSession();
    expect(secretGet).toHaveBeenCalledOnce();
  });

  it('sees what another bundle did when it is read again', async () => {
    await saveSession(alice);
    store.clear();
    expect(await loadSession()).toEqual(alice);
    expect(await reloadSession()).toBeNull();
  });

  it('is forgotten once past its time', async () => {
    await saveSession({ ...alice, expiresAt: 1_000 });
    forgetSessionInMemory();
    expect(await loadSession()).toBeNull();
    expect(store.size).toBe(0);
  });

  it('is nobody when the store holds something else', async () => {
    store.set('session', '{"token":12}');
    expect(await loadSession()).toBeNull();
    store.set('session', 'not json');
    expect(await reloadSession()).toBeNull();
  });

  it('is nobody when the store cannot be read', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    vi.mocked(secretGet).mockRejectedValueOnce(new Error('no keystore'));
    expect(await loadSession()).toBeNull();
  });

  it('is gone from the device once cleared', async () => {
    await saveSession(alice);
    await clearSession();
    expect(currentSession()).toBeNull();
    expect(store.size).toBe(0);
  });

  it('tells who listens when someone signs in or out', async () => {
    await loadSession();
    const heard = vi.fn();
    const stop = onSessionChange(heard);
    await saveSession(alice);
    await clearSession();
    stop();
    await saveSession(alice);
    expect(heard.mock.calls).toEqual([[alice], [null]]);
  });
});
