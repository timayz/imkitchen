import { get, remove, set } from 'sparkling-secure-store';

/**
 * The few secrets the app keeps, where the platform keeps secrets: sealed by
 * the Android Keystore, in the iOS Keychain (methods/secure-store). Every
 * bundle is its own JS runtime: what one writes, the others read from here.
 */

/** What `key` holds, `null` when it holds nothing. */
export function secretGet(key: string): Promise<string | null> {
  return new Promise((resolve, reject) => {
    get({ key }, (res) => {
      if (res.code === 1) resolve(res.value);
      else reject(new Error(`secure store, reading ${key}: ${res.msg}`));
    });
  });
}

export function secretSet(key: string, value: string): Promise<void> {
  return new Promise((resolve, reject) => {
    set({ key, value }, (res) => {
      if (res.code === 1) resolve();
      else reject(new Error(`secure store, writing ${key}: ${res.msg}`));
    });
  });
}

export function secretRemove(key: string): Promise<void> {
  return new Promise((resolve, reject) => {
    remove({ key }, (res) => {
      if (res.code === 1) resolve();
      else reject(new Error(`secure store, removing ${key}: ${res.msg}`));
    });
  });
}
