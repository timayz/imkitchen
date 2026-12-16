import { useEffect, useRef, useState } from '@lynx-js/react';

import { NetworkError, errorMessage, fieldMessage } from '../../lib/api/client.js';
import type { EntryBody } from '../../lib/api/list.js';
import { type Plat, type PlatPage, listPlats } from '../../lib/api/plats.js';
import { type RecipePage, type RecipeSummary, listRecipes } from '../../lib/api/recipes.js';
import { t } from '../../lib/i18n/index.js';
import { back, pageParams } from '../../lib/nav.js';
import { keptRead } from '../../lib/reads.js';
import { whole } from '../../lib/recipe-form.js';
import { madeOf } from '../../lib/recipe-text.js';
import { overPlats, waitingWrites } from '../../lib/waiting.js';
import { readSettings, say } from '../../lib/writes.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { Screen } from '../../ui/Screen.js';
import { TextField } from '../../ui/TextField.js';
import './App.css';

/** How long the search waits for the next keystroke before it asks. */
const SEARCH_DELAY_MS = 350;

/** A page of something to pick among. */
interface Page<T> {
  items: T[];
  /** What `after` takes to read the page that follows; left out on the last one. */
  next?: string;
}

/**
 * What is found of the dishes, or of the recipes: the most recent first, a
 * page at a time, or those `q` is found in. When the api cannot be reached,
 * the most recent are those the device `kept` (`lib/reads.ts`).
 */
function useFound<T>(
  ask: (asked: { q: string; after?: string }) => Promise<Page<T>>,
  kept: () => Promise<T[] | null>
) {
  // `null` until the api answered.
  const [items, setItems] = useState<T[] | null>(null);
  const [next, setNext] = useState<string | undefined>(undefined);
  const [failure, setFailure] = useState<unknown>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  // What the ones shown were searched for.
  const [searched, setSearched] = useState('');
  const q = useRef('');
  // Only the last thing asked is shown: an answer that comes late is dropped.
  const turn = useRef(0);

  const failed = (asked: number) => (err: unknown) => {
    if (asked !== turn.current) return;
    setFailure(err);
    setLoadingMore(false);
    if (!(err instanceof NetworkError) || q.current !== '') return;
    void kept().then((items) => {
      if (asked !== turn.current || items === null) return;
      setSearched('');
      setItems(items);
      setNext(undefined);
      // What is shown is enough to pick from.
      setFailure(null);
    });
  };

  /** Reads the first page again, in place of what is shown. */
  const find = (typed: string = q.current) => {
    const asked = ++turn.current;
    q.current = typed;
    ask({ q: typed }).then((page) => {
      if (asked !== turn.current) return;
      setSearched(typed);
      setItems(page.items);
      setNext(page.next);
      setFailure(null);
      setLoadingMore(false);
    }, failed(asked));
  };

  const more = () => {
    if (loadingMore || next === undefined) return;
    const asked = ++turn.current;
    setLoadingMore(true);
    ask({ q: q.current, after: next }).then((page) => {
      if (asked !== turn.current) return;
      setItems((shown) => [...(shown ?? []), ...page.items]);
      setNext(page.next);
      setFailure(null);
      setLoadingMore(false);
    }, failed(asked));
  };

  return { items, next, failure, loadingMore, searched, find, more };
}

/**
 * Where a meal is picked by hand, `meal-pick.lynx.bundle`: one more on the
 * list when it is opened without an `entry`, one in the place of the entry
 * `entry` otherwise (`title` is what that one cooks, `servings` for how
 * many).
 *
 * A meal is one of the dishes or of the recipes of the user, cooked for so
 * many people: as many as their settings say, or as the meal it replaces,
 * until another number is typed. The most recent of each are shown, or
 * those a search finds, and a tap picks one: it goes to the api as it was
 * picked, and what the api refuses is said under it. Without a connection
 * it is kept to be sent later (`lib/writes.ts`), and the list shows it.
 */
export function App() {
  const params = pageParams();
  const replaces = params.entry ?? '';
  // The field keeps its own text; the form holds it as it is typed.
  const servings = useRef(params.servings ?? '');
  // The field of the servings starts again once the settings said for how many.
  const [servingsTurn, setServingsTurn] = useState(0);
  // What was picked, and what the api refused of it.
  const [picked, setPicked] = useState<string | null>(null);
  const [failure, setFailure] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  // Told apart from `busy`, which only changes with the next render: a meal
  // must not be put on the list twice.
  const picking = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const q = useRef('');

  const dishes = useFound<Plat>(
    (asked) => listPlats(asked).then((page) => ({ items: page.plats, next: page.next })),
    async () => {
      const page = await keptRead<PlatPage>('plats');
      return page && overPlats(page.plats, await waitingWrites());
    }
  );
  const recipes = useFound<RecipeSummary>(
    (asked) => listRecipes(asked).then((page) => ({ items: page.recipes, next: page.next })),
    async () => (await keptRead<RecipePage>('recipes'))?.recipes ?? null
  );

  const find = () => {
    clearTimeout(timer.current);
    dishes.find(q.current);
    recipes.find(q.current);
  };

  useEffect(() => {
    find();
    if (params.servings === undefined) {
      // Left blank when the settings cannot be read: the api goes by them.
      void readSettings().then(
        (settings) => {
          if (servings.current !== '') return;
          servings.current = String(settings.list.servings);
          setServingsTurn((turn) => turn + 1);
        },
        () => {}
      );
    }
    return () => clearTimeout(timer.current);
  }, []);

  const search = (typed: string) => {
    const asked = typed.trim();
    if (asked === q.current) return;
    q.current = asked;
    clearTimeout(timer.current);
    timer.current = setTimeout(find, SEARCH_DELAY_MS);
  };

  /** Hands the meal `meal` is to the api, then goes back to the list. */
  const pick = async (
    key: string,
    meal: EntryBody,
    shown: { recipe?: RecipeSummary; plat?: Plat }
  ) => {
    if (picking.current) return;
    picking.current = true;
    setBusy(true);
    setPicked(key);
    setFailure(null);
    const body = { ...meal, servings: whole(servings.current) };
    try {
      // `say` leaves the mark the list reads again by.
      if (replaces === '') await say({ kind: 'list.add', body, ...shown });
      else await say({ kind: 'list.replace', entry: replaces, body, ...shown });
      back();
    } catch (err) {
      setFailure(err);
      picking.current = false;
      setBusy(false);
    }
  };

  /** What the api refused of the meal `key`, the most precise it said. */
  const refusal = (key: string): string | undefined => {
    if (failure === null || picked !== key) return undefined;
    return (
      fieldMessage(failure, 'servings') ??
      fieldMessage(failure, 'recipe_id') ??
      fieldMessage(failure, 'plat_id') ??
      errorMessage(failure)
    );
  };

  const unread = dishes.failure ?? recipes.failure;
  const loaded = dishes.items !== null && recipes.items !== null;
  const none = loaded && dishes.items!.length === 0 && recipes.items!.length === 0;
  // Nothing to pick, and nothing was searched for: no recipe at all.
  const nothing = none && dishes.searched === '' && recipes.searched === '';

  /** A dish or a recipe to pick: `key` tells it from the others. */
  const row = (
    key: string,
    index: number,
    title: string,
    made: string,
    meal: EntryBody,
    shown: { recipe?: RecipeSummary; plat?: Plat }
  ) => {
    const refused = refusal(key);
    return (
      <view key={key} className={index === 0 ? 'pick__row' : 'pick__row row--divided'}>
        <view
          id={`pick-${key}`}
          className={busy ? 'row pick__meal--off' : 'row'}
          accessibility-element={true}
          accessibility-label={t('pick.choose_of', { title })}
          accessibility-traits="button"
          bindtap={busy ? undefined : () => void pick(key, meal, shown)}
        >
          <view className="pick__body">
            <text className="body" text-maxline="2">
              {title}
            </text>
            {made !== '' && (
              <text className="small pick__made-of" text-maxline="1">
                {made}
              </text>
            )}
          </view>
          <text className="pick__add">+</text>
        </view>
        {refused !== undefined && (
          <text id={`pick-${key}-error`} className="field__error pick__refusal">
            {refused}
          </text>
        )}
      </view>
    );
  };

  return (
    <Screen>
      <scroll-view className="page__scroll" scroll-orientation="vertical">
        <view className="content">
          <BackLink id="pick-back" label={t('common.cancel')} />
          <text id="pick-title" className="h1">
            {t(replaces === '' ? 'pick.add.title' : 'pick.replace.title')}
          </text>
          {replaces !== '' && params.title !== undefined && (
            <text id="pick-replaces" className="muted">
              {t('pick.replaces', { title: params.title })}
            </text>
          )}
          <TextField
            key={servingsTurn}
            id="pick-servings"
            label={t('settings.servings')}
            type="number"
            value={servings.current}
            onChange={(value) => (servings.current = value)}
            maxlength={4}
            error={fieldMessage(failure, 'servings')}
          />
          {nothing ? (
            <text id="pick-nothing" className="muted">
              {t('pick.nothing')}
            </text>
          ) : (
            <>
              <text className="muted">{t('pick.hint')}</text>
              <TextField
                id="pick-search"
                label={t('pick.search')}
                bare={true}
                placeholder={t('pick.search')}
                value=""
                onChange={search}
                maxlength={100}
                confirmType="search"
                onConfirm={find}
              />
            </>
          )}
          {unread !== null && (
            <view className="failure">
              <text id="pick-unread" className="notice notice--error">
                {errorMessage(unread)}
              </text>
              <Button id="pick-retry" kind="quiet" label={t('common.retry')} onTap={find} />
            </view>
          )}
          {none && !nothing && unread === null && (
            <text id="pick-none" className="muted">
              {t('pick.none_found')}
            </text>
          )}

          {dishes.items !== null && dishes.items.length > 0 && (
            <>
              <text className="h2">{t('tabs.dishes')}</text>
              <view id="pick-dishes" className="card">
                {dishes.items.map((plat, index) =>
                  row(
                    `dish-${plat.id}`,
                    index,
                    plat.name,
                    madeOf(plat),
                    { plat_id: plat.id },
                    { plat }
                  )
                )}
              </view>
              {dishes.next !== undefined && (
                <Button
                  id="pick-more-dishes"
                  kind="quiet"
                  label={t('dishes.more')}
                  onTap={dishes.more}
                  disabled={dishes.loadingMore}
                />
              )}
            </>
          )}

          {recipes.items !== null && recipes.items.length > 0 && (
            <>
              <text className="h2">{t('tabs.recipes')}</text>
              <view id="pick-recipes" className="card">
                {recipes.items.map((recipe, index) =>
                  row(
                    `recipe-${recipe.id}`,
                    index,
                    recipe.title,
                    '',
                    { recipe_id: recipe.id },
                    { recipe }
                  )
                )}
              </view>
              {recipes.next !== undefined && (
                <Button
                  id="pick-more-recipes"
                  kind="quiet"
                  label={t('recipes.more')}
                  onTap={recipes.more}
                  disabled={recipes.loadingMore}
                />
              )}
            </>
          )}
        </view>
      </scroll-view>
    </Screen>
  );
}
