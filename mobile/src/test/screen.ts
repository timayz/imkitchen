import { fireEvent } from '@lynx-js/react/testing-library';
import type { Mock } from 'vitest';

/** What the tests of a screen do to it, and what they read of what it asked. */

export function answer(status: number, body: unknown = ''): Response {
  const text = typeof body === 'string' ? body : JSON.stringify(body);
  return { status, text: async () => text } as unknown as Response;
}

/** A refusal, in the one shape the api has for them. */
export function refusal(status: number, code: string, message: string, fields?: unknown[]) {
  return answer(status, { error: { code, message, fields } });
}

export function find(id: string) {
  return elementTree.root!.querySelector(`#${id}`);
}

export function tap(id: string) {
  fireEvent.tap(find(id)!);
}

/**
 * What the host input says as the user types. The element goes by its
 * selector: `fireEvent` does not take the `<input>` jsdom makes of it.
 */
export function type(id: string, value: string) {
  fireEvent(
    lynx.createSelectorQuery().select(`#${id}`) as unknown as Element,
    Object.assign(new Event('bindEvent:input'), { detail: { value } })
  );
}

export interface Asked {
  method: string;
  url: string;
  /** The JSON that was sent, or the bytes when it was not JSON. */
  body: unknown;
  headers: Record<string, string>;
}

/** Everything `fetchMock` was asked, in order. */
export function asked(fetchMock: Mock<typeof fetch>): Asked[] {
  return fetchMock.mock.calls.map(([url, init]) => ({
    method: init?.method ?? 'GET',
    url: String(url),
    body: typeof init?.body === 'string' ? JSON.parse(init.body) : init?.body,
    headers: (init?.headers ?? {}) as Record<string, string>,
  }));
}
