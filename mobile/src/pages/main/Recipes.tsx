import { useEffect, useRef, useState } from '@lynx-js/react';

import { NetworkError, errorMessage } from '../../lib/api/client.js';
import { type RecipeSummary, listRecipes } from '../../lib/api/recipes.js';
import { lastChange } from '../../lib/changes.js';
import { keptRecipes } from '../../lib/cooking.js';
import { t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { push } from '../../lib/nav.js';
import { Button } from '../../ui/Button.js';
import { EmptyState } from '../../ui/EmptyState.js';
import { Loading } from '../../ui/Loading.js';
import { RecipeCard } from '../../ui/RecipeCard.js';
import { TextField } from '../../ui/TextField.js';
import './Recipes.css';

/** How long the search waits for the next keystroke before it asks. */
const SEARCH_DELAY_MS = 350;
/** The list of the api follows its commands a moment later: asked again then. */
const SETTLE_MS = 1500;

/**
 * The recipes of the user, the most recent first, a page at a time, and
 * what is typed searched in their titles and their ingredients. A recipe is
 * opened, written and imported on a screen of its own, pushed on top.
 *
 * Without a connection, the recipes the device has read are listed in their
 * place (`lib/cooking.ts`): each opens as it was last read, to be cooked.
 */
export function Recipes() {
  // `null` until the api answered.
  const [recipes, setRecipes] = useState<RecipeSummary[] | null>(null);
  const [next, setNext] = useState<string | undefined>(undefined);
  const [failure, setFailure] = useState<unknown>(null);
  // What the device has read, shown while the api cannot be reached.
  const [kept, setKept] = useState<RecipeSummary[]>([]);
  const [loadingMore, setLoadingMore] = useState(false);
  // What is typed, and what the recipes shown were searched for.
  const q = useRef('');
  const [searched, setSearched] = useState('');
  // Only the last thing asked is shown: an answer that comes late is dropped.
  const turn = useRef(0);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // The mark the other screens left when the list was last read.
  const seen = useRef('');

  /** Reads the first page again, in place of what is shown. */
  const load = () => {
    const asked = ++turn.current;
    const typed = q.current;
    listRecipes({ q: typed }).then(
      (page) => {
        if (asked !== turn.current) return;
        setSearched(typed);
        setRecipes(page.recipes);
        setNext(page.next);
        setFailure(null);
        setLoadingMore(false);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        setFailure(err);
        setLoadingMore(false);
        if (err instanceof NetworkError) void keptRecipes().then(setKept);
      }
    );
  };

  const more = () => {
    if (loadingMore || next === undefined) return;
    const asked = ++turn.current;
    setLoadingMore(true);
    listRecipes({ q: q.current, after: next }).then(
      (page) => {
        if (asked !== turn.current) return;
        setRecipes((shown) => [...(shown ?? []), ...page.recipes]);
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
    void lastChange('recipes').then((mark) => (seen.current = mark));
    load();
    return () => clearTimeout(timer.current);
  }, []);

  // Back in front: read again when a screen pushed on top wrote a recipe,
  // and once more for the list of the api to have followed.
  useShown(() => {
    void lastChange('recipes').then((mark) => {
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
        onConfirm={load}
      />
      {failure !== null && (
        <view className="failure">
          <text id="recipes-error" className="notice notice--error">
            {errorMessage(failure)}
          </text>
          <Button id="recipes-retry" kind="quiet" label={t('common.retry')} onTap={load} />
        </view>
      )}
      {recipes === null && failure === null && <Loading id="recipes-loading" kind="cards" />}
      {recipes !== null && recipes.length === 0 && failure === null && (
        <EmptyState
          id="recipes-none"
          title={t(searched === '' ? 'recipes.empty.title' : 'recipes.none_found')}
          text={t(searched === '' ? 'recipes.empty' : 'recipes.none_found.text', { q: searched })}
        />
      )}
      {recipes === null && failure !== null && kept.length > 0 && (
        <>
          <text id="recipes-kept" className="h2">
            {t('recipes.kept')}
          </text>
          {kept.map((recipe) => (
            <RecipeCard
              key={recipe.id}
              recipe={recipe}
              onTap={() => void push('recipe', { id: recipe.id })}
            />
          ))}
        </>
      )}
      {recipes?.map((recipe) => (
        <RecipeCard
          key={recipe.id}
          recipe={recipe}
          onTap={() => void push('recipe', { id: recipe.id })}
        />
      ))}
      {next !== undefined && (
        <Button
          id="recipes-more"
          kind="quiet"
          label={t('recipes.more')}
          onTap={more}
          disabled={loadingMore}
        />
      )}
    </>
  );
}
