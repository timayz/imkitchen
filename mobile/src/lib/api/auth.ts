import {
  type Account,
  type Session,
  clearSession,
  currentSession,
  saveSession,
} from '../session.js';
import { at, request } from './client.js';

/**
 * Creating an account, signing in and out (`/v1/auth/*`), and who the
 * session of this device signs in (`/v1/account`).
 *
 * Registering and signing in take the same two steps on one route: asked
 * without a code, the api mails one to the address and answers 202; asked
 * again with it, it answers 201 and the session.
 */

/** What registers and what signs in. */
export interface Credentials {
  email: string;
  password: string;
  /** The mailed code: left out to ask for it, given to finish. */
  code?: string;
}

/** How far a registration or a sign-in went. */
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

async function open(thing: string, credentials: Credentials): Promise<Opening> {
  const code = credentials.code?.trim();
  const answer = await request<SignedIn | { status: 'code_sent' }>(at('auth', thing), {
    method: 'POST',
    body: {
      email: credentials.email.trim(),
      password: credentials.password,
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

/** Signs in with `credentials` on this device. */
export function signIn(credentials: Credentials): Promise<Opening> {
  return open('sign-in', credentials);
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
 * Asks the api who the session of this device signs in, and keeps what it
 * says: the name they changed elsewhere, the time the api gave the session
 * by its being used. A session the api ended is forgotten by the client
 * (`onSessionChange`); an api that cannot be reached leaves it as it is.
 */
export async function refreshSession(): Promise<void> {
  const asked = currentSession();
  if (!asked) return;
  let me: Me;
  try {
    me = (await request<Me>(at('account'))).body;
  } catch {
    return;
  }
  // Unless the user signed out, or in again, while the api was answering.
  const held = currentSession();
  if (!held || held.token !== asked.token) return;
  const same =
    held.expiresAt === me.expires_at &&
    held.user.id === me.user.id &&
    held.user.email === me.user.email &&
    held.user.name === me.user.name &&
    held.user.role === me.user.role;
  if (same) return;
  await saveSession({ token: held.token, expiresAt: me.expires_at, user: me.user }).catch(() => {});
}
