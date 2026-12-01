import { fireEvent } from '@lynx-js/react/testing-library';
import type { Mock } from 'vitest';

import { forgetShown } from '../lib/lifecycle.js';

/** What the tests of a screen do to it, and what they read of what it asked. */

export function answer(status: number, body: unknown = ''): Response {
  const text = typeof body === 'string' ? body : JSON.stringify(body);
  return { status, text: async () => text } as unknown as Response;
}

/** A refusal, in the one shape the api has for them. */
export function refusal(status: number, code: string, message: string, fields?: unknown[]) {
  return answer(status, { error: { code, message, fields } });
}

const drawn = new WeakMap<Element, string>();

/**
 * Draws every item of every `<list>`, as a host with a screen tall enough
 * for them all would: a list only draws the items it is asked for, and
 * here nothing asks. What was drawn before is drawn anew.
 */
export function drawLists() {
  elementTree.root?.querySelectorAll('list').forEach((list) => {
    // Every change of its items since it was made, as the host is told them.
    const told = list.getAttribute('update-list-info') ?? '[]';
    // Drawn since: what `waitFor` asks again at every change is left alone.
    if (drawn.get(list) === told) return;
    drawn.set(list, told);
    const changes = JSON.parse(told) as {
      insertAction: unknown[];
      removeAction: unknown[];
    }[];
    const count = changes.reduce(
      (items, change) => items + change.insertAction.length - change.removeAction.length,
      0
    );
    list.replaceChildren();
    for (let index = 0; index < count; index++) {
      elementTree.enterListItemAtIndex(list as never, index);
    }
  });
}

export function find(id: string) {
  drawLists();
  return elementTree.root!.querySelector(`#${id}`);
}

/**
 * The user scrolled near the end of the list `id`.
 */
export function scrollToEnd(id: string) {
  fireEvent(
    lynx.createSelectorQuery().select(`#${id}`) as unknown as Element,
    new Event('bindEvent:scrolltolower')
  );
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

/**
 * The container is back in front, as the hosts say it: with every event
 * that tells of it, one after the other.
 */
export function comeBack() {
  forgetShown();
  const emitter = lynx.getJSModule('GlobalEventEmitter');
  ['onEnterForeground', 'onShow', 'viewAppeared'].forEach((event) => emitter.emit(event, []));
}
