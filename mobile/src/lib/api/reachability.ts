/**
 * Whether the api answered the last time it was asked. The client sets it;
 * the screens read it to say that the app is offline.
 */
let offline = false;

type Listener = (offline: boolean) => void;
const listeners = new Set<Listener>();

export function isOffline(): boolean {
  return offline;
}

export function setOffline(next: boolean): void {
  if (next === offline) return;
  offline = next;
  listeners.forEach((listener) => listener(next));
}

export function onOfflineChange(listener: Listener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
