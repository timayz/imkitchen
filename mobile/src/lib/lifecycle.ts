import { useEffect, useRef } from '@lynx-js/react';

/**
 * What says a container is in front again: Sparkling's own event on
 * Android (`viewAppeared`, which is all that reaches a page there) and
 * Lynx's. More than one may come for the same return.
 */
const EVENTS = ['viewAppeared', 'onShow', 'onEnterForeground'];

/**
 * Calls `shown` each time the container is back in front: the screen pushed
 * on top of it was closed, or the app came back from the background.
 */
export function useShown(shown: () => void): void {
  const latest = useRef(shown);
  latest.current = shown;

  useEffect(() => {
    const emitter = lynx.getJSModule?.('GlobalEventEmitter');
    if (!emitter) return;
    const onShow = () => latest.current();
    EVENTS.forEach((event) => emitter.addListener(event, onShow));
    return () => EVENTS.forEach((event) => emitter.removeListener(event, onShow));
  }, []);
}
