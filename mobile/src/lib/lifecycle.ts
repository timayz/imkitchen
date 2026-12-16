import { useEffect, useRef } from '@lynx-js/react';

/**
 * What says a container is in front again: Sparkling's own event on
 * Android (`viewAppeared`, which is all that reaches a page there) and
 * Lynx's. More than one may come for the same return.
 */
const EVENTS = ['viewAppeared', 'onShow', 'onEnterForeground'];

/**
 * How long after one of them the others say the same return: the hosts
 * send them one after the other, and nobody leaves and comes back in less.
 */
const SAME_RETURN_MS = 1000;

/**
 * How long what a screen shows is taken as the api says it. Past it, what
 * comes in front reads again: another device may have written since.
 */
export const STALE_MS = 60_000;

// One return is said once to everything that listens in this bundle,
// whatever the number of events that told of it.
const listeners = new Set<() => void>();
let heard: unknown;
let last = 0;

function returned(): void {
  const now = Date.now();
  // A clock that went back is no reason to stay deaf.
  if (now >= last && now - last < SAME_RETURN_MS) return;
  last = now;
  [...listeners].forEach((listener) => listener());
}

function listen(): void {
  const emitter = lynx.getJSModule?.('GlobalEventEmitter');
  if (!emitter || emitter === heard) return;
  heard = emitter;
  EVENTS.forEach((event) => emitter.addListener(event, returned));
}

/**
 * Calls `shown` each time the container is back in front: the screen pushed
 * on top of it was closed, or the app came back from the background. Once
 * per return, whatever events said it.
 */
export function useShown(shown: () => void): void {
  const latest = useRef(shown);
  latest.current = shown;

  useEffect(() => {
    const listener = () => latest.current();
    listeners.add(listener);
    listen();
    return () => void listeners.delete(listener);
  }, []);
}

/**
 * Calls `front` each time what `active` says is shown comes in front: it
 * is shown again (a tab is selected again), or the container is back in
 * front while it is. Not when it is first shown: it has just been read.
 */
export function useFront(active: boolean, front: () => void): void {
  const latest = useRef(front);
  latest.current = front;
  const was = useRef(active);

  useEffect(() => {
    if (active && !was.current) latest.current();
    was.current = active;
  }, [active]);

  useShown(() => {
    if (was.current) latest.current();
  });
}

/** For the tests: the next event says a return of its own. */
export function forgetShown(): void {
  last = 0;
}
