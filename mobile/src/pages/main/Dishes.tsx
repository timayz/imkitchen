import { useEffect, useRef, useState } from '@lynx-js/react';

import { NetworkError, errorMessage } from '../../lib/api/client.js';
import { type Plat, type PlatPage, listPlats } from '../../lib/api/plats.js';
import { onOfflineChange } from '../../lib/api/reachability.js';
import { lastChange, settlesIn } from '../../lib/changes.js';
import { t } from '../../lib/i18n/index.js';
import { STALE_MS, useFront } from '../../lib/lifecycle.js';
import { push } from '../../lib/nav.js';
import { keepRead, keptRead } from '../../lib/reads.js';
import { overPlats, useWaiting } from '../../lib/waiting.js';
import { afterWrites } from '../../lib/writes.js';
import { Button } from '../../ui/Button.js';
import { EmptyState } from '../../ui/EmptyState.js';
import { DishCard } from '../../ui/DishCard.js';
import { TextField } from '../../ui/TextField.js';
import { Apart } from './Apart.js';
import { NEXT_PAGE_AT, type TabProps } from './tab.js';

/** How long the search waits for the next keystroke before it asks. */
const SEARCH_DELAY_MS = 350;
/** The list of the api follows its commands a moment later: asked again then. */
const SETTLE_MS = 1500;

/**
 * The marks the other screens left about what the list shows: the dishes,
 * and the recipes they are made of.
 */
function marks(): Promise<string[]> {
  return Promise.all([lastChange('plats'), lastChange('recipes')]);
}

/** Whether `page` is what the list already starts with, and ends as it does. */
function shows(shown: Plat[] | null, next: string | undefined, page: PlatPage): boolean {
  if (shown === null || shown.length < page.plats.length) return false;
  if (shown.length === page.plats.length && next !== page.next) return false;
  return JSON.stringify(shown.slice(0, page.plats.length)) === JSON.stringify(page.plats);
}

/**
 * The dishes of the user, the most recent first, a page at a time, and what
 * is typed searched in their names. A dish is opened on a screen of its
 * own, pushed on top. Above them, the recipes that are in no dish, each a
 * tap from being one (`Apart.tsx`).
 *
 * They are a `<list>`, read a page at a time as it is scrolled, and read
 * again once when they come back in front changed or long after they were
 * read, as the recipes are (`Recipes.tsx`).
 *
 * The first page is kept on the device as the api last said it
 * (`lib/reads.ts`): it is shown at once, then as the api says it, and alone
 * when the api cannot be reached. A dish deleted without a connection is
 * no longer listed, and the api told later (`lib/writes.ts`).
 */
export interface DishesProps extends TabProps {
  /** Every recipe is asked for, in place of the dishes. */
  onRecipes?: () => void;
}

export function Dishes({ active = true, above, onRecipes = () => {} }: DishesProps) {
  // `null` until the device or the api said them.
  const [read, setPlats] = useState<Plat[] | null>(null);
  // The dishes that wait to be deleted are already gone, and stay so once
  // the api was told, until its list has followed.
  const waiting = useWaiting();
  const deleting = waiting.flatMap(({ write }) => (write.kind === 'plat.delete' ? [write.id] : []));
  const deleted = useRef<string[]>([]);
  // Whether what is being read is the list once it has followed.
  const followed = useRef(false);
  const plats =
    read && overPlats(read, waiting).filter((plat) => !deleted.current.includes(plat.id));
  const [next, setNext] = useState<string | undefined>(undefined);
  const [failure, setFailure] = useState<unknown>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  // Told apart from `loadingMore`, which only changes with the next render.
  const reading = useRef(false);
  // What is typed, and what the dishes shown were searched for.
  const q = useRef('');
  const [searched, setSearched] = useState('');
  // Only the last thing asked is shown: an answer that comes late is dropped.
  const turn = useRef(0);
  // How many times the first page was read: what is read with it follows.
  const [reads, setReads] = useState(0);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // The marks the other screens left when the list was last read.
  const seen = useRef('');
  // When the api last said the first page, and what is shown since.
  const readAt = useRef(0);
  const shown = useRef<{ plats: Plat[] | null; next: string | undefined }>({
    plats: null,
    next: undefined,
  });
  shown.current = { plats: read, next };

  /**
   * Reads the first page again, in place of what is shown; `quietly`, what
   * is shown stays when the api says the same, pages read since included.
   */
  const load = (quietly = false) => {
    const asked = ++turn.current;
    const typed = q.current;
    reading.current = false;
    asking.current++;
    afterWrites(() => listPlats({ q: typed })).then(
      (page) => {
        asking.current--;
        if (asked !== turn.current) return;
        readAt.current = Date.now();
        setFailure(null);
        setLoadingMore(false);
        if (quietly && shows(shown.current.plats, shown.current.next, page)) return;
        setSearched(typed);
        setReads((count) => count + 1);
        if (followed.current) {
          followed.current = false;
          deleted.current = [];
        }
        setPlats(page.plats);
        setNext(page.next);
        if (typed === '') void keepRead('plats', page);
      },
      (err: unknown) => {
        asking.current--;
        if (asked !== turn.current) return;
        setFailure(err);
        setLoadingMore(false);
      }
    );
  };

  // How many times the first page is being read.
  const asking = useRef(0);
  // Whether the api did not answer the last thing it was asked.
  const unread = useRef(false);
  unread.current = failure !== null;

  const more = () => {
    if (reading.current || next === undefined) return;
    reading.current = true;
    const asked = ++turn.current;
    setLoadingMore(true);
    listPlats({ q: q.current, after: next }).then(
      (page) => {
        if (asked !== turn.current) return;
        reading.current = false;
        setPlats((had) => [...(had ?? []), ...page.plats]);
        setNext(page.next);
        setFailure(null);
        setLoadingMore(false);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        reading.current = false;
        setFailure(err);
        setLoadingMore(false);
      }
    );
  };

  const later = (ms: number, then: () => void = load) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      timer.current = undefined;
      then();
    }, ms);
  };

  /** Whether nothing is being read, nor about to be. */
  const idle = () => timer.current === undefined && !reading.current;

  useEffect(() => {
    void marks().then((mark) => (seen.current = mark.join('/')));
    // What the device keeps is shown at once, until the api answers.
    void keptRead<PlatPage>('plats').then((page) => {
      if (Array.isArray(page?.plats)) setPlats((had) => had ?? page.plats);
    });
    load();
    // The api answers again: it is asked what it could not say.
    const stop = onOfflineChange((offline) => {
      // Unless it is the answer to what is being asked that says so.
      if (!offline && unread.current && asking.current === 0) load();
    });
    return () => {
      stop();
      clearTimeout(timer.current);
    };
  }, []);

  // In front again: read again when another screen wrote a dish or one of
  // the recipes, once the list of the api has followed, or when it was read
  // long ago.
  useFront(active, () => {
    void marks().then((mark) => {
      if (mark.join('/') !== seen.current) {
        seen.current = mark.join('/');
        later(settlesIn(...mark));
      } else if (idle() && Date.now() - readAt.current > STALE_MS) {
        load(true);
      }
    });
  });

  // A dish that waited to be deleted no longer does: the api was told, or
  // refused. Its list says which, once it has followed.
  const waited = useRef<string[]>([]);
  useEffect(() => {
    const sent = waited.current.filter((id) => !deleting.includes(id));
    waited.current = deleting;
    if (sent.length === 0) return;
    deleted.current = [...deleted.current, ...sent];
    later(SETTLE_MS, () => {
      followed.current = true;
      load();
    });
  }, [deleting.join()]);

  /**
   * A dish was made of a recipe that was in none: it is listed at once,
   * the most recent, and the list read again once the api's has followed.
   */
  const made = (plat: Plat) => {
    setPlats((had) => [plat, ...(had ?? []).filter((one) => one.id !== plat.id)]);
    void marks().then((mark) => (seen.current = mark.join('/')));
    later(SETTLE_MS);
  };

  const search = (typed: string) => {
    const asked = typed.trim();
    if (asked === q.current) return;
    q.current = asked;
    later(SEARCH_DELAY_MS);
  };

  // Without a connection, the dishes as they were last read are enough.
  const offline = failure instanceof NetworkError && plats !== null && q.current === '';

  return (
    <list
      id="dishes-list"
      className="shell__scroll"
      list-type="single"
      span-count={1}
      scroll-orientation="vertical"
      lower-threshold-item-count={NEXT_PAGE_AT}
      bindscrolltolower={more}
    >
      <list-item key="head" item-key="head">
        <view className="listed listed--head">
          {above}
          <TextField
            id="dishes-search"
            label={t('dishes.search')}
            bare={true}
            placeholder={t('dishes.search')}
            value=""
            onChange={search}
            maxlength={100}
            confirmType="search"
            onConfirm={() => load()}
          />
          {offline && (
            <text id="dishes-offline" className="notice notice--quiet">
              {t('offline.kept')}
            </text>
          )}
          {failure !== null && !offline && (
            <view className="failure">
              <text id="dishes-error" className="notice notice--error">
                {errorMessage(failure)}
              </text>
              <Button
                id="dishes-retry"
                kind="quiet"
                label={t('common.retry')}
                onTap={() => load()}
              />
            </view>
          )}
          {plats !== null && plats.length === 0 && (failure === null || offline) && (
            <EmptyState
              id="dishes-none"
              text={t(searched === '' ? 'dishes.empty' : 'dishes.none_found')}
            />
          )}
          {plats !== null && failure === null && (
            <Apart q={searched} turn={reads} onMade={made} onAll={onRecipes} />
          )}
        </view>
      </list-item>
      {(plats ?? []).map((plat) => (
        <list-item key={plat.id} item-key={`dish-${plat.id}`}>
          <view className="listed">
            <DishCard plat={plat} onTap={() => void push('dish', { id: plat.id })} />
          </view>
        </list-item>
      ))}
      <list-item key="foot" item-key="foot">
        <view className="listed listed--foot">
          {next !== undefined && (
            <Button
              id="dishes-more"
              kind="quiet"
              label={t('dishes.more')}
              onTap={more}
              disabled={loadingMore}
            />
          )}
        </view>
      </list-item>
    </list>
  );
}
