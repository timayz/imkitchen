import { useEffect, useRef, useState } from '@lynx-js/react';

import { NetworkError, errorMessage } from '../../lib/api/client.js';
import { type Plat, type PlatPage, listPlats } from '../../lib/api/plats.js';
import { onOfflineChange } from '../../lib/api/reachability.js';
import { lastChange } from '../../lib/changes.js';
import { t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { push } from '../../lib/nav.js';
import { keepRead, keptRead } from '../../lib/reads.js';
import { overPlats, useWaiting } from '../../lib/waiting.js';
import { afterWrites } from '../../lib/writes.js';
import { Button } from '../../ui/Button.js';
import { EmptyState } from '../../ui/EmptyState.js';
import { DishCard } from '../../ui/DishCard.js';
import { TextField } from '../../ui/TextField.js';

/** How long the search waits for the next keystroke before it asks. */
const SEARCH_DELAY_MS = 350;
/** The list of the api follows its commands a moment later: asked again then. */
const SETTLE_MS = 1500;

/**
 * The marks the other screens left about what the list shows: the dishes,
 * and the recipes they are made of.
 */
async function marks(): Promise<string> {
  const [plats, recipes] = await Promise.all([lastChange('plats'), lastChange('recipes')]);
  return `${plats}/${recipes}`;
}

/**
 * The dishes of the user, the most recent first, a page at a time, and what
 * is typed searched in their names. A dish is opened and composed on a
 * screen of its own, pushed on top.
 *
 * The first page is kept on the device as the api last said it
 * (`lib/reads.ts`): it is shown at once, then as the api says it, and alone
 * when the api cannot be reached. A dish deleted without a connection is
 * no longer listed, and the api told later (`lib/writes.ts`).
 */
export function Dishes() {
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
  // What is typed, and what the dishes shown were searched for.
  const q = useRef('');
  const [searched, setSearched] = useState('');
  // Only the last thing asked is shown: an answer that comes late is dropped.
  const turn = useRef(0);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // The marks the other screens left when the list was last read.
  const seen = useRef('');

  /** Reads the first page again, in place of what is shown. */
  const load = () => {
    const asked = ++turn.current;
    const typed = q.current;
    afterWrites(() => listPlats({ q: typed })).then(
      (page) => {
        if (asked !== turn.current) return;
        setSearched(typed);
        if (followed.current) {
          followed.current = false;
          deleted.current = [];
        }
        setPlats(page.plats);
        setNext(page.next);
        setFailure(null);
        setLoadingMore(false);
        if (typed === '') void keepRead('plats', page);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        setFailure(err);
        setLoadingMore(false);
      }
    );
  };

  // Whether the api did not answer the last thing it was asked.
  const unread = useRef(false);
  unread.current = failure !== null;

  const more = () => {
    if (loadingMore || next === undefined) return;
    const asked = ++turn.current;
    setLoadingMore(true);
    listPlats({ q: q.current, after: next }).then(
      (page) => {
        if (asked !== turn.current) return;
        setPlats((shown) => [...(shown ?? []), ...page.plats]);
        setNext(page.next);
        setFailure(null);
        setLoadingMore(false);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        setFailure(err);
        setLoadingMore(false);
      }
    );
  };

  const later = (ms: number) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(load, ms);
  };

  useEffect(() => {
    void marks().then((mark) => (seen.current = mark));
    // What the device keeps is shown at once, until the api answers.
    void keptRead<PlatPage>('plats').then((page) => {
      if (Array.isArray(page?.plats)) setPlats((shown) => shown ?? page.plats);
    });
    load();
    // The api answers again: it is asked what it could not say.
    const stop = onOfflineChange((offline) => {
      if (!offline && unread.current) load();
    });
    return () => {
      stop();
      clearTimeout(timer.current);
    };
  }, []);

  // Back in front: read again when a screen pushed on top wrote a dish or
  // one of the recipes, and once more for the list of the api to have
  // followed.
  useShown(() => {
    void marks().then((mark) => {
      if (mark === seen.current) return;
      seen.current = mark;
      load();
      later(SETTLE_MS);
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
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      followed.current = true;
      load();
    }, SETTLE_MS);
  }, [deleting.join()]);

  const search = (typed: string) => {
    const asked = typed.trim();
    if (asked === q.current) return;
    q.current = asked;
    later(SEARCH_DELAY_MS);
  };

  // Without a connection, the dishes as they were last read are enough.
  const offline = failure instanceof NetworkError && plats !== null && q.current === '';

  return (
    <>
      <Button id="dishes-new" label={t('dishes.new')} onTap={() => void push('dish-edit')} />
      <TextField
        id="dishes-search"
        label={t('dishes.search')}
        bare={true}
        placeholder={t('dishes.search')}
        value=""
        onChange={search}
        maxlength={100}
        confirmType="search"
        onConfirm={load}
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
          <Button id="dishes-retry" kind="quiet" label={t('common.retry')} onTap={load} />
        </view>
      )}
      {plats !== null && plats.length === 0 && (failure === null || offline) && (
        <EmptyState
          id="dishes-none"
          text={t(searched === '' ? 'dishes.empty' : 'dishes.none_found')}
        />
      )}
      {plats?.map((plat) => (
        <DishCard key={plat.id} plat={plat} onTap={() => void push('dish', { id: plat.id })} />
      ))}
      {next !== undefined && (
        <Button
          id="dishes-more"
          kind="quiet"
          label={t('dishes.more')}
          onTap={more}
          disabled={loadingMore}
        />
      )}
    </>
  );
}
