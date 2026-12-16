import { getItem, setItem } from 'sparkling-storage';

/**
 * What one bundle tells the others it changed. Every bundle is its own JS
 * runtime: a screen pushed on top of the tabs that writes a recipe leaves a
 * mark here (`sparkling-storage`, nothing secret), and the tab reads it when
 * it is back in front, to read its list again only when there is a reason.
 */

/** What a mark is left about. */
export type Changed = 'recipes' | 'plats' | 'list';

/** Namespace inside the native key/value store. */
const BIZ = 'imkitchen';

function key(what: Changed): string {
  return `changed.${what}`;
}

/** Leaves a mark: `what` is no longer as the other bundles read it. */
export function noteChange(what: Changed): Promise<void> {
  return new Promise((resolve) => {
    // A mark that could not be left only costs a list its freshness.
    setItem({ key: key(what), data: String(Date.now()), biz: BIZ }, () => resolve());
  });
}

/** The last mark left about `what`: `''` when there is none. */
export function lastChange(what: Changed): Promise<string> {
  return new Promise((resolve) => {
    getItem({ key: key(what), biz: BIZ }, (res) => {
      const mark = res.code === 1 ? res.data?.data : undefined;
      resolve(mark === undefined || mark === null ? '' : String(mark));
    });
  });
}

/**
 * How long the lists of the api take to follow its commands: what a mark
 * says changed is in them that long after it was left.
 */
const SETTLE_MS = 1500;

/**
 * How long until the api's lists show what `marks` say changed, 0 once
 * they do: a list read before would be read again.
 */
export function settlesIn(...marks: string[]): number {
  const now = Date.now();
  const left = marks.map((mark) => Number(mark) + SETTLE_MS - now);
  // A mark from a clock that was ahead waits no longer than any other.
  return Math.min(SETTLE_MS, Math.max(0, ...left.filter((ms) => !Number.isNaN(ms))));
}
