import { useEffect, useRef, useState } from '@lynx-js/react';

import { NetworkError, errorMessage } from '../../lib/api/client.js';
import { onOfflineChange } from '../../lib/api/reachability.js';
import { type RecipePage, type RecipeSummary, listRecipes } from '../../lib/api/recipes.js';
import { lastChange, settlesIn } from '../../lib/changes.js';
import { keptRecipes } from '../../lib/cooking.js';
import { t } from '../../lib/i18n/index.js';
import { STALE_MS, useFront } from '../../lib/lifecycle.js';
import { push } from '../../lib/nav.js';
import { keepRead, keptRead } from '../../lib/reads.js';
import { Button } from '../../ui/Button.js';
import { EmptyState } from '../../ui/EmptyState.js';
import { Loading } from '../../ui/Loading.js';
import { RecipeCard } from '../../ui/RecipeCard.js';
import { TextField } from '../../ui/TextField.js';
import { NEXT_PAGE_AT, type TabProps } from './tab.js';
import './Recipes.css';

/** How long the search waits for the next keystroke before it asks. */
const SEARCH_DELAY_MS = 350;

/** Whether `page` is what the list already starts with, and ends as it does. */
function shows(shown: RecipeSummary[] | null, next: string | undefined, page: RecipePage): boolean {
  if (shown === null || shown.length < page.recipes.length) return false;
  if (shown.length === page.recipes.length && next !== page.next) return false;
  return JSON.stringify(shown.slice(0, page.recipes.length)) === JSON.stringify(page.recipes);
}

/**
 * The recipes of the user, the most recent first, a page at a time, and
 * what is typed searched in their titles and their ingredients. A recipe is
 * opened, written and imported on a screen of its own, pushed on top.
 *
 * They are a `<list>`: only the recipes on the screen are drawn, in the
 * same few cards whatever their number, and the page that follows is read
 * as the user gets near the end of the one they scroll.
 *
 * Back in front, the list is read again once, when another screen wrote a
 * recipe (`lib/changes.ts`) and the list of the api has had the time to
 * follow, or when it was read long ago; what it then says the same is left
 * as it is, with the pages read after the first.
 *
 * The first page is kept on the device as the api last said it
 * (`lib/reads.ts`): it is shown at once, then as the api says it, and alone
 * when the api cannot be reached. A device that never read it lists the
 * recipes it has read in its place (`lib/cooking.ts`): each opens as it was
 * last read, to be cooked.
 */
export function Recipes({ active = true, above }: TabProps) {
  // `null` until the api answered.
  const [recipes, setRecipes] = useState<RecipeSummary[] | null>(null);
  const [next, setNext] = useState<string | undefined>(undefined);
  const [failure, setFailure] = useState<unknown>(null);
  // What the device has read, shown while the api cannot be reached.
  const [kept, setKept] = useState<RecipeSummary[]>([]);
  const [loadingMore, setLoadingMore] = useState(false);
  // Told apart from `loadingMore`, which only changes with the next render.
  const reading = useRef(false);
  // What is typed, and what the recipes shown were searched for.
  const q = useRef('');
  const [searched, setSearched] = useState('');
  // Only the last thing asked is shown: an answer that comes late is dropped.
  const turn = useRef(0);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // The mark the other screens left when the list was last read.
  const seen = useRef('');
  // When the api last said the first page, and what is shown since.
  const readAt = useRef(0);
  const shown = useRef<{ recipes: RecipeSummary[] | null; next: string | undefined }>({
    recipes: null,
    next: undefined,
  });
  shown.current = { recipes, next };

  /**
   * Reads the first page again, in place of what is shown; `quietly`, what
   * is shown stays when the api says the same, pages read since included.
   */
  const load = (quietly = false) => {
    const asked = ++turn.current;
    const typed = q.current;
    reading.current = false;
    asking.current++;
    listRecipes({ q: typed }).then(
      (page) => {
        asking.current--;
        if (asked !== turn.current) return;
        readAt.current = Date.now();
        setFailure(null);
        setLoadingMore(false);
        if (quietly && shows(shown.current.recipes, shown.current.next, page)) return;
        setSearched(typed);
        setRecipes(page.recipes);
        setNext(page.next);
        if (typed === '') void keepRead('recipes', page);
      },
      (err: unknown) => {
        asking.current--;
        if (asked !== turn.current) return;
        setFailure(err);
        setLoadingMore(false);
        if (err instanceof NetworkError) void keptRecipes().then(setKept);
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
    listRecipes({ q: q.current, after: next }).then(
      (page) => {
        if (asked !== turn.current) return;
        reading.current = false;
        setRecipes((had) => [...(had ?? []), ...page.recipes]);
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

  const later = (ms: number, quietly = false) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      timer.current = undefined;
      load(quietly);
    }, ms);
  };

  /** Whether nothing is being read, nor about to be. */
  const idle = () => timer.current === undefined && !reading.current;

  useEffect(() => {
    void lastChange('recipes').then((mark) => (seen.current = mark));
    // What the device keeps is shown at once, until the api answers.
    void keptRead<RecipePage>('recipes').then((page) => {
      if (Array.isArray(page?.recipes)) setRecipes((had) => had ?? page.recipes);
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

  // In front again: read again when another screen wrote a recipe, once the
  // list of the api has followed, or when it was read long ago.
  useFront(active, () => {
    void lastChange('recipes').then((mark) => {
      if (mark !== seen.current) {
        seen.current = mark;
        later(settlesIn(mark));
      } else if (idle() && Date.now() - readAt.current > STALE_MS) {
        load(true);
      }
    });
  });

  const search = (typed: string) => {
    const asked = typed.trim();
    if (asked === q.current) return;
    q.current = asked;
    later(SEARCH_DELAY_MS);
  };

  // Without a connection, the recipes as they were last read are enough.
  const offline = failure instanceof NetworkError && recipes !== null && q.current === '';

  // The recipes the device has read stand in for a list never read.
  const stoodIn = recipes === null && failure !== null && kept.length > 0;
  const cards = recipes ?? (stoodIn ? kept : []);

  return (
    <list
      id="recipes-list"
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
          <view className="recipes__actions">
            <view className="recipes__action">
              <Button
                id="recipes-new"
                label={t('recipes.new')}
                onTap={() => void push('recipe-edit')}
              />
            </view>
            <view className="recipes__action">
              <Button
                id="recipes-import"
                kind="quiet"
                label={t('recipes.import')}
                onTap={() => void push('recipe-import')}
              />
            </view>
          </view>
          <TextField
            id="recipes-search"
            label={t('recipes.search')}
            bare={true}
            placeholder={t('recipes.search')}
            value=""
            onChange={search}
            maxlength={100}
            confirmType="search"
            onConfirm={() => load()}
          />
          {offline && (
            <text id="recipes-offline" className="notice notice--quiet">
              {t('offline.kept')}
            </text>
          )}
          {failure !== null && !offline && (
            <view className="failure">
              <text id="recipes-error" className="notice notice--error">
                {errorMessage(failure)}
              </text>
              <Button
                id="recipes-retry"
                kind="quiet"
                label={t('common.retry')}
                onTap={() => load()}
              />
            </view>
          )}
          {recipes === null && failure === null && <Loading id="recipes-loading" kind="cards" />}
          {recipes !== null && recipes.length === 0 && (failure === null || offline) && (
            <EmptyState
              id="recipes-none"
              title={t(searched === '' ? 'recipes.empty.title' : 'recipes.none_found')}
              text={t(searched === '' ? 'recipes.empty' : 'recipes.none_found.text', {
                q: searched,
              })}
            />
          )}
          {stoodIn && (
            <text id="recipes-kept" className="h2">
              {t('recipes.kept')}
            </text>
          )}
        </view>
      </list-item>
      {cards.map((recipe) => (
        <list-item key={recipe.id} item-key={`recipe-${recipe.id}`}>
          <view className="listed">
            <RecipeCard recipe={recipe} onTap={() => void push('recipe', { id: recipe.id })} />
          </view>
        </list-item>
      ))}
      <list-item key="foot" item-key="foot">
        <view className="listed listed--foot">
          {next !== undefined && (
            <Button
              id="recipes-more"
              kind="quiet"
              label={t('recipes.more')}
              onTap={more}
              disabled={loadingMore}
            />
          )}
        </view>
      </list-item>
    </list>
  );
}
