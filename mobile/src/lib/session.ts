import { claimKitchen } from './cooking.js';
import { type Locale, speak } from './i18n/index.js';
import { secretGet, secretRemove, secretSet } from './secure-store.js';

/** A user, as the api tells of them. */
export interface Account {
  id: string;
  /** The address they sign in with. */
  email: string;
  name: string;
  role: 'user' | 'admin';
}

/**
 * The session the api opened for this device. The token is all that signs
 * the user in; the rest is what the api said of them last, for the screens
 * to show without asking again.
 */
export interface Session {
  token: string;
  /** Unix seconds: when the api ends the session, if it is not used. */
  expiresAt: number;
  user: Account;
  /**
   * The language they chose to read, in their settings; left out when they
   * chose none, and the app is then in the language of the device.
   */
  language?: Locale;
}

const KEY = 'session';

/** `undefined` until the store was read. */
let current: Session | null | undefined;

type Listener = (session: Session | null) => void;
const listeners = new Set<Listener>();

function settle(session: Session | null) {
  // The first read is answered to who asked for it; nothing changed yet.
  const changed = current !== undefined && current !== session;
  current = session;
  // Before the screens are told: they render in it.
  speak(session?.language);
  if (changed) listeners.forEach((listener) => listener(session));
}

function parse(kept: string | null): Session | null {
  if (!kept) return null;
  try {
    const session = JSON.parse(kept) as Partial<Session> | null;
    if (
      session &&
      typeof session.token === 'string' &&
      typeof session.expiresAt === 'number' &&
      session.user
    ) {
      return session as Session;
    }
  } catch {
    // Not what `saveSession` writes: nobody is signed in.
  }
  return null;
}

function expired(session: Session): boolean {
  return session.expiresAt * 1000 <= Date.now();
}

/**
 * The session kept on this device, `null` when nobody is signed in. The
 * store is read once per bundle; `reloadSession` reads it again. A session
 * past its time is forgotten here, without asking the api.
 */
export async function loadSession(): Promise<Session | null> {
  if (current !== undefined) return current;
  return reloadSession();
}

/** Reads the store again: another bundle may have signed in or out since. */
export async function reloadSession(): Promise<Session | null> {
  let session: Session | null = null;
  try {
    session = parse(await secretGet(KEY));
    if (session && expired(session)) {
      session = null;
      await secretRemove(KEY);
    }
  } catch (err) {
    // A store that cannot be read signs nobody in.
    console.error(err);
  }
  settle(session);
  return session;
}

/** What `loadSession` found, without waiting: `null` before it was asked. */
export function currentSession(): Session | null {
  return current ?? null;
}

/** Keeps `session` on this device, in place of the one it held. */
export async function saveSession(session: Session): Promise<void> {
  await secretSet(KEY, JSON.stringify(session));
  // What the device keeps of a kitchen is its user's alone.
  await claimKitchen(session.user.id);
  settle(session);
}

/**
 * Forgets the session of this device. In memory whatever the store answers:
 * the app is signed out for as long as it runs.
 */
export async function clearSession(): Promise<void> {
  settle(null);
  await secretRemove(KEY);
}

/**
 * Calls `listener` when the session of this bundle changes: someone signed
 * in or out, the api ended it, or it says something new of its user.
 */
export function onSessionChange(listener: Listener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** For the tests: as if the bundle had just started. */
export function forgetSessionInMemory(): void {
  current = undefined;
  speak(null);
  listeners.clear();
}
