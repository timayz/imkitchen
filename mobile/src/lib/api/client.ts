import { API_BASE_URL, APP_VERSION } from '../config.js';
import { hostProps, os } from '../device.js';
import { locale, t } from '../i18n/index.js';
import { clearSession, currentSession, loadSession } from '../session.js';
import { setOffline } from './reachability.js';

/**
 * The imkitchen api over HTTP (`api/README.md` says what every endpoint
 * follows). The app writes nothing itself: what a user does is a command of
 * the api's (`command`, `create`), sent with the token of their session, and
 * what they see is read from it (`read`).
 *
 * The Lynx `fetch` has no cookie jar, follows no redirect and has no abort
 * signal: the api asks for none of them. It has no `FormData` and no `Blob`
 * either, but takes an `ArrayBuffer` as a body, which is how a picture is
 * sent (`upload`).
 */

/** A field of a body the api refused, as it worded it for the person. */
export interface FieldRefusal {
  /** The path of the field in the body: `name`, `ingredients[2].quantity`. */
  field: string;
  code: string;
  message: string;
  /** The bounds the value is held to, when it has some. */
  params?: Record<string, unknown>;
}

/** The one shape of the api's refusals. */
interface ErrorBody {
  error: { code: string; message: string; fields?: FieldRefusal[] };
}

/**
 * A refusal of the api. `message` is the api's own sentence, in the language
 * the request asked for (`Accept-Language`, the language of the device).
 */
export class ApiError extends Error {
  constructor(
    /** The status it was answered with. */
    public readonly status: number,
    /** The stable word of the refusal: `invalid_credentials`, … */
    public readonly code: string,
    message: string,
    /** With `validation_failed`: what each field does not hold. */
    public readonly fields: FieldRefusal[] = []
  ) {
    super(message);
    this.name = 'ApiError';
  }

  /** What the api says of the field `name`, when it refused it. */
  field(name: string): string | undefined {
    return this.fields.find((refused) => refused.field === name)?.message;
  }
}

/**
 * The api did not answer, or not the way it answers: whether it did what was
 * asked is not known.
 */
export class NetworkError extends Error {
  constructor(
    message: string,
    public readonly cause?: unknown,
    /** The api was not reached at all: it took nothing of what was sent. */
    public readonly unreached = false
  ) {
    super(message);
    this.name = 'NetworkError';
  }

  /** Whether what was asked was a command, which was then not made. */
  command = false;
}

/** What a screen says of a request that failed, in the user's language. */
export function errorMessage(err: unknown): string {
  if (err instanceof ApiError && err.message) return err.message;
  // A command that reaches a screen this way is one that cannot wait for
  // the api (`lib/writes.ts` keeps those that can).
  if (err instanceof NetworkError)
    return t(err.command ? 'error.offline.command' : 'error.offline');
  return t('error.unexpected');
}

/** What the api says of the field `name` of a body it refused. */
export function fieldMessage(err: unknown, name: string): string | undefined {
  return err instanceof ApiError ? err.field(name) : undefined;
}

export type Method = 'GET' | 'POST' | 'PUT' | 'DELETE';

export interface RequestOptions {
  method?: Method;
  /** Sent as JSON. */
  body?: unknown;
  /** Sent as it is, in place of a JSON body: a picture. */
  bytes?: { data: ArrayBuffer; contentType: string };
  /** Sent without the token of the session: registering, signing in. */
  anonymous?: boolean;
  /** How long the api is waited for before it is given up. */
  timeoutMs?: number;
}

/** What the api answered: the status tells a command's steps apart. */
export interface Answer<T> {
  status: number;
  /** `undefined` when the api had nothing to say (204). */
  body: T;
}

const TIMEOUT_MS = 15_000;

/** A segment of an address: an id is written as it is. */
export type Segment = string | number;

/** The address of `thing` under the version of the api the app speaks. */
export function at(...thing: Segment[]): string {
  return `/v1/${thing.map((segment) => encodeURIComponent(String(segment))).join('/')}`;
}

/** Who asks, as the sign-in history of the account keeps it. */
function userAgent(): string {
  const system = [os() === 'ios' ? 'iOS' : 'Android', hostProps().osVersion]
    .filter(Boolean)
    .join(' ');
  return `imkitchen-mobile/${APP_VERSION} (${system})`;
}

const commandListeners = new Set<() => void>();

/**
 * Calls `listener` each time the api took a command of this bundle: what
 * follows the commands of the user (the tutorial) reads again then.
 */
export function onCommand(listener: () => void): () => void {
  commandListeners.add(listener);
  return () => commandListeners.delete(listener);
}

/** Rejects with a `NetworkError` after `ms`; the call itself keeps running. */
function withTimeout<T>(promise: Promise<T>, ms: number): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new NetworkError(`no answer after ${ms} ms`)), ms);
    promise.then(
      (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      (err: unknown) => {
        clearTimeout(timer);
        reject(err);
      }
    );
  });
}

/**
 * Asks the api for `path` and answers what it said. A refusal rejects with
 * an `ApiError`, an api that cannot be reached with a `NetworkError`. A
 * request whose token no longer signs anyone in (401) forgets the session:
 * whoever listens to `onSessionChange` shows the sign-in again.
 */
export async function request<T>(path: string, options: RequestOptions = {}): Promise<Answer<T>> {
  const headers: Record<string, string> = {
    Accept: 'application/json',
    // The language the api words its refusals in.
    'Accept-Language': locale(),
    'User-Agent': userAgent(),
  };
  const session = options.anonymous ? null : await loadSession();
  if (session) headers.Authorization = `Bearer ${session.token}`;

  const method = options.method ?? 'GET';
  let body: string | ArrayBuffer | undefined;
  if (options.bytes) {
    headers['Content-Type'] = options.bytes.contentType;
    body = options.bytes.data;
  } else if (options.body !== undefined) {
    headers['Content-Type'] = 'application/json';
    body = JSON.stringify(options.body);
  }

  /** The api did not answer `method`, or not as itself. */
  const unanswered = (err: NetworkError): NetworkError => {
    err.command = method !== 'GET';
    return err;
  };

  const timeoutMs = options.timeoutMs ?? TIMEOUT_MS;
  let response: Response;
  let text: string;
  try {
    response = await withTimeout(
      fetch(`${API_BASE_URL}${path}`, { method, headers, body }),
      timeoutMs
    );
    text = response.status === 204 ? '' : await withTimeout(response.text(), timeoutMs);
  } catch (err) {
    setOffline(true);
    // Given up on after a while, it may still have been reached.
    throw unanswered(
      err instanceof NetworkError ? err : new NetworkError('the api cannot be reached', err, true)
    );
  }
  // The Lynx `fetch` does not reject when the host cannot be reached: it
  // resolves with a status of its own (499, or 0) and no body.
  if (response.status === 499 || response.status === 0) {
    setOffline(true);
    throw unanswered(
      new NetworkError(`the api cannot be reached (${response.status})`, undefined, true)
    );
  }
  setOffline(false);

  let json: unknown;
  try {
    json = text ? JSON.parse(text) : undefined;
  } catch (err) {
    // Something between the app and the api answered in its place.
    throw unanswered(
      new NetworkError(`${path} answered ${response.status}, and not as the api does`, err)
    );
  }

  if (response.status < 200 || response.status >= 300) {
    const refusal = (json as Partial<ErrorBody> | undefined)?.error;
    if (!refusal || typeof refusal.code !== 'string') {
      throw unanswered(
        new NetworkError(`${path} answered ${response.status}, and not as the api refuses`)
      );
    }
    // Unless the user signed in again while the api was answering.
    if (response.status === 401 && session && currentSession()?.token === session.token) {
      await clearSession().catch(() => {});
    }
    throw new ApiError(response.status, refusal.code, refusal.message ?? '', refusal.fields ?? []);
  }

  if (method !== 'GET' && session) {
    commandListeners.forEach((listener) => {
      try {
        listener();
      } catch {
        // The command went through, whatever follows it.
      }
    });
  }
  return { status: response.status, body: json as T };
}

/** What may be asked of a list, after the `?` of its address. */
export type Query = Record<string, string | number | undefined>;

/** What the api says of `thing`: `read(['recipes', id])`, `read(['recipes'], { q })`. */
export async function read<T>(thing: Segment[], query: Query = {}): Promise<T> {
  const asked = Object.entries(query)
    .filter(([, value]) => value !== undefined && value !== '')
    .map(([name, value]) => `${encodeURIComponent(name)}=${encodeURIComponent(String(value))}`)
    .join('&');
  const answer = await request<T>(asked ? `${at(...thing)}?${asked}` : at(...thing));
  return answer.body;
}

/**
 * Sends the command `method` on `thing`, with `body` as its JSON when it
 * takes one: `command('PUT', ['account', 'profile'], { name })`.
 */
export async function command(
  method: Exclude<Method, 'GET'>,
  thing: Segment[],
  body?: unknown
): Promise<void> {
  await request<unknown>(at(...thing), { method, body });
}

/**
 * Sends a command that creates something (a `POST` on `thing`) and answers
 * what the api says it created, with its id.
 */
export async function create<T>(thing: Segment[], body: unknown, timeoutMs?: number): Promise<T> {
  const answer = await request<T>(at(...thing), { method: 'POST', body, timeoutMs });
  return answer.body;
}

/** How long the api is given to take a picture: it is heavy, and worked on. */
const UPLOAD_TIMEOUT_MS = 60_000;

/**
 * Sets `thing` to the file `data` is, sent as it is with its own type: the
 * one body of the api that is not JSON (`PUT /v1/recipes/{id}/image`).
 */
export async function upload(
  thing: Segment[],
  data: ArrayBuffer,
  contentType: string
): Promise<void> {
  await request<unknown>(at(...thing), {
    method: 'PUT',
    bytes: { data, contentType },
    timeoutMs: UPLOAD_TIMEOUT_MS,
  });
}
