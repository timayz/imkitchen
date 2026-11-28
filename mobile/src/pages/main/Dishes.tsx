import { useEffect, useRef, useState } from '@lynx-js/react';

import { errorMessage } from '../../lib/api/client.js';
import { type Plat, listPlats } from '../../lib/api/plats.js';
import { lastChange } from '../../lib/changes.js';
import { t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { push } from '../../lib/nav.js';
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
 */
export function Dishes() {
  // `null` until the api answered.
  const [plats, setPlats] = useState<Plat[] | null>(null);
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
    listPlats({ q: typed }).then(
      (page) => {
        if (asked !== turn.current) return;
        setSearched(typed);
        setPlats(page.plats);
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
    load();
    return () => clearTimeout(timer.current);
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

  const search = (typed: string) => {
    const asked = typed.trim();
    if (asked === q.current) return;
    q.current = asked;
    later(SEARCH_DELAY_MS);
  };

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
      {failure !== null && (
        <view className="failure">
          <text id="dishes-error" className="notice notice--error">
            {errorMessage(failure)}
          </text>
          <Button id="dishes-retry" kind="quiet" label={t('common.retry')} onTap={load} />
        </view>
      )}
      {plats !== null && plats.length === 0 && failure === null && (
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
