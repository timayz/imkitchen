import { getItem, setItem } from 'sparkling-storage';

/**
 * What the app keeps on the device that is no secret: the local store of
 * the platform (`sparkling-storage`), a value under a key, written as JSON.
 * Every bundle is its own JS runtime: what one keeps, the others read from
 * here. The store takes nothing back: a key that holds nothing holds `''`.
 */

/** Namespace inside the native key/value store. */
const BIZ = 'imkitchen';

/** What `key` holds, `null` when it holds nothing that reads. */
export function kept<T>(key: string): Promise<T | null> {
  return new Promise((resolve) => {
    try {
      getItem({ key, biz: BIZ }, (res) => {
        const data: unknown = res.code === 1 ? res.data?.data : undefined;
        if (typeof data !== 'string' || data === '') return resolve(null);
        try {
          resolve(JSON.parse(data) as T);
        } catch {
          resolve(null);
        }
      });
    } catch {
      // A host without the store: nothing is kept.
      resolve(null);
    }
  });
}

/** Keeps `value` under `key`, in place of what it held; `null` empties it. */
export function keep(key: string, value: unknown): Promise<void> {
  return new Promise((resolve) => {
    try {
      const data = value === null ? '' : JSON.stringify(value);
      // What could not be kept is only missed the next time it is looked for.
      setItem({ key, data, biz: BIZ }, () => resolve());
    } catch {
      resolve();
    }
  });
}

/**
 * Where the groceries are kept (`lib/groceries.ts`): the items and the
 * aisles as the api last said them, and what the user checked since. Named here for what
 * forgets a kitchen (`lib/cooking.ts`) to empty them without the api.
 */
export const GROCERIES_ITEMS = 'groceries.items';
export const GROCERIES_WAITING = 'groceries.waiting';
export const GROCERIES_AISLES = 'groceries.aisles';

/**
 * Where what the api said is kept, by resource (`lib/reads.ts`), and the
 * commands that wait for it to answer (`lib/waiting.ts`): each under a key
 * of its own, found again through the list of them.
 */
export const READS = 'reads.kept';
export const WRITES = 'writes.waiting';
export const WRITES_REFUSED = 'writes.refused';

export function readKey(resource: string): string {
  return `read.${resource}`;
}

export function writeKey(id: string): string {
  return `write.${id}`;
}
