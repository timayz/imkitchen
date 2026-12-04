import {
  type Account,
  type Session,
  clearSession,
  currentSession,
  saveSession,
} from '../session.js';
import { spoken } from '../i18n/index.js';
import { readSettings } from '../writes.js';
import { at, command, read, request } from './client.js';
import type { Settings } from './settings.js';

/**
 * Creating an account, signing in and out (`/v1/auth/*`), and who the
 * session of this device signs in and what they do with their account
 * (`/v1/account/*`).
 *
 * Signing in is one step: the address and its password, answered 201 and
 * the session. Registering takes two on one route: asked without a code,
 * the api mails one to the address and answers 202; asked again with it, it
 * answers 201 and the session. So does a forgotten password, and so does the
 * sign-in of an administrator, the only one the api asks a code.
 */

/** What registers and what signs in. */
export interface Credentials {
  email: string;
  password: string;
  /** The mailed code: left out to ask for it, given to finish. */
  code?: string;
}

/** What sets a new password for who forgot theirs. */
export interface Reset {
  email: string;
  /** The new password: at both steps, the api says what it does not take of it before it mails. */
  password?: string;
  /** The mailed code: left out to ask for it, given to finish. */
  code?: string;
}

/** How far a registration, a sign-in or a forgotten password went. */
export type Opening =
  /** A code was mailed to the address: the same again with the code finishes. */
  | { status: 'code_sent' }
  /** The session is open and kept on this device. */
  | { status: 'signed_in'; session: Session };

/** A session just opened: the only time the api says its token. */
interface SignedIn {
  token: string;
  /** Unix seconds. */
  expires_at: number;
  user: Account;
}

/** Who a token signs in, and until when if it is not used again. */
interface Me {
  expires_at: number;
  user: Account;
}

async function open(thing: string, asked: Reset): Promise<Opening> {
  const code = asked.code?.trim();
  const answer = await request<SignedIn | { status: 'code_sent' }>(at('auth', thing), {
    method: 'POST',
    body: {
      email: asked.email.trim(),
      ...(asked.password === undefined ? {} : { password: asked.password }),
      ...(code ? { code } : {}),
    },
    anonymous: true,
  });
  if (answer.status === 202 || !('token' in answer.body)) return { status: 'code_sent' };
  const { token, expires_at, user } = answer.body;
  const session: Session = { token, expiresAt: expires_at, user };
  await saveSession(session);
  return { status: 'signed_in', session };
}

/** Creates the account of `credentials` and signs it in on this device. */
export function register(credentials: Credentials): Promise<Opening> {
  return open('register', credentials);
}

/**
 * Signs in with `credentials` on this device. No code is mailed for it, but
 * to an administrator: the api then answers that one is on its way.
 */
export function signIn(credentials: Credentials): Promise<Opening> {
  return open('sign-in', credentials);
}

/**
 * Sets a new password for whoever reads the address. Asked without a code,
 * the api mails one to the address, and answers the same for an address
 * nobody registered; asked again with the code, it ends every session of the
 * user and signs them in on this device.
 */
export function resetPassword(reset: Reset): Promise<Opening> {
  return open('password-reset', reset);
}

/** How long signing out waits for the api. */
const SIGN_OUT_TIMEOUT_MS = 5_000;

/**
 * Ends the session of this device, at the api and here. Whoever asks is
 * signed out, the api answering or not: a session it could not be told to
 * end lasts until it expires, with nothing left on the device that opens it.
 */
export async function signOut(): Promise<void> {
  if (currentSession()) {
    try {
      await request<void>(at('auth', 'sign-out'), {
        method: 'POST',
        timeoutMs: SIGN_OUT_TIMEOUT_MS,
      });
    } catch {
      // Signed out all the same.
    }
  }
  await clearSession();
}

/**
 * Asks the api who the session of this device signs in and what language
 * they chose, and keeps what it says: the name they changed elsewhere, the
 * language they set on another device, the time the api gave the session by
 * its being used. A session the api ended is forgotten by the client
 * (`onSessionChange`); an api that cannot be reached leaves it as it is.
 */
export async function refreshSession(): Promise<void> {
  const asked = currentSession();
  if (!asked) return;
  let me: Me;
  let settings: Settings | null;
  try {
    [me, settings] = await Promise.all([
      request<Me>(at('account')).then((answer) => answer.body),
      // Settings that cannot be read leave the language as it is; one the
      // user chose that the api was not told yet stands.
      readSettings().catch(() => null),
    ]);
  } catch {
    return;
  }
  // Unless the user signed out, or in again, while the api was answering.
  const held = currentSession();
  if (!held || held.token !== asked.token) return;
  const language = settings ? spoken(settings.language) : held.language;
  const same =
    held.expiresAt === me.expires_at &&
    held.user.id === me.user.id &&
    held.user.email === me.user.email &&
    held.user.name === me.user.name &&
    held.user.role === me.user.role &&
    held.language === language;
  if (same) return;
  await saveSession({
    token: held.token,
    expiresAt: me.expires_at,
    user: me.user,
    language,
  }).catch(() => {});
}

/** Sets the name the account shows, at the api and in the session kept here. */
export async function updateProfile(name: string): Promise<void> {
  const asked = currentSession();
  await command('PUT', ['account', 'profile'], { name });
  const held = currentSession();
  if (!held || held.token !== asked?.token) return;
  // The api keeps the name trimmed.
  await saveSession({ ...held, user: { ...held.user, name: name.trim() } }).catch(() => {});
}

/**
 * Sets a new password for who knows the current one. Every other session of
 * the user ends; the one of this device stays.
 */
export function changePassword(currentPassword: string, password: string): Promise<void> {
  return command('PUT', ['account', 'password'], { current_password: currentPassword, password });
}

/** Ends every other session of the user; the one of this device stays. */
export function signOutEverywhereElse(): Promise<void> {
  return command('POST', ['account', 'sign-out-everywhere']);
}

/** A device the account is signed in on: a session of the user. */
export interface Device {
  id: string;
  /** What signed in, when the api knows it: a browser, or `imkitchen`. */
  app: string | null;
  /** The system the device runs, when the api knows it. */
  system: string | null;
  /** Unix seconds. */
  started_at: number;
  /** Unix seconds, exact to the day. */
  last_used_at: number;
  /** Whether it is this device. */
  current: boolean;
}

/** The devices the user is signed in on, this one first. */
export async function getDevices(): Promise<Device[]> {
  const answer = await read<{ sessions: Device[] }>(['account', 'sessions']);
  return answer.sessions;
}

/** Signs the device `id` out: it is refused at its next request. */
export function signOutDevice(id: string): Promise<void> {
  return command('DELETE', ['account', 'sessions', id]);
}

/**
 * Deletes the account of the user, for who types its password once more,
 * with all it keeps; and forgets the session of this device, which the api
 * ended with every other.
 */
export async function deleteAccount(password: string): Promise<void> {
  // Not a `command`: nothing is left to read again once it went through.
  await request<void>(at('account', 'delete'), { method: 'POST', body: { password } });
  await clearSession();
}
