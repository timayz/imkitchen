import { useEffect, useRef, useState } from '@lynx-js/react';

import { errorMessage, fieldMessage } from '../../lib/api/client.js';
import { MAX_RECIPES, createPlat, editPlat, getPlat } from '../../lib/api/plats.js';
import { type RecipeSummary, listRecipes } from '../../lib/api/recipes.js';
import { noteChange } from '../../lib/changes.js';
import { asking, takeOver } from '../../lib/lacking.js';
import { useShown } from '../../lib/lifecycle.js';
import { t } from '../../lib/i18n/index.js';
import { back, pageParams, push, replace } from '../../lib/nav.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { Screen } from '../../ui/Screen.js';
import { TextField } from '../../ui/TextField.js';
import './App.css';

/** How long the search waits for the next keystroke before it asks. */
const SEARCH_DELAY_MS = 350;

/**
 * The form a dish is composed with, `dish-edit.lynx.bundle`: a new one when
 * it is opened without an `id`, the dish `id` recomposed otherwise.
 *
 * A dish is its name and recipes of the user, picked among theirs: the
 * recipes of the dish come first, in the order they are served, each moved
 * earlier or later or taken out; under them the other recipes, the most
 * recent first or the ones a search finds, each added with a tap. The dish
 * is sent as a whole, and what the api refuses of it is said under the name,
 * under the recipes or under the one recipe it refused.
 *
 * A recipe the dish lacks is written or imported from here, on a screen
 * pushed on top: the form stays under it as it was left, and picks the
 * recipe that screen made when it is back in front (`lib/lacking.ts`).
 */
export function App() {
  const opened = pageParams().id ?? '';
  // The field keeps its own text; the form holds it as it is typed.
  const name = useRef('');
  const [ready, setReady] = useState(opened === '');
  // The recipes of the dish, in the order they are served.
  const [chosen, setChosen] = useState<RecipeSummary[]>([]);
  const [busy, setBusy] = useState(false);
  // Told apart from `busy`, which only changes with the next render: a dish
  // must not be composed twice.
  const saving = useRef(false);
  const [failure, setFailure] = useState<unknown>(null);
  // What was sent last: which recipe each refused id of the body is.
  const sent = useRef<string[]>([]);

  // The recipes to pick among, `null` until the api answered, and what
  // they were searched for.
  const [recipes, setRecipes] = useState<RecipeSummary[] | null>(null);
  const [next, setNext] = useState<string | undefined>(undefined);
  const [recipesFailure, setRecipesFailure] = useState<unknown>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const q = useRef('');
  const [searched, setSearched] = useState('');
  // Only the last thing asked is shown: an answer that comes late is dropped.
  const turn = useRef(0);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const load = () => {
    setFailure(null);
    getPlat(opened).then(
      (plat) => {
        name.current = plat.name;
        setChosen(plat.recipes);
        setReady(true);
      },
      (err: unknown) => setFailure(err)
    );
  };

  /** Reads the first page of the recipes again, in place of what is shown. */
  const find = () => {
    const asked = ++turn.current;
    const typed = q.current;
    listRecipes({ q: typed }).then(
      (page) => {
        if (asked !== turn.current) return;
        setSearched(typed);
        setRecipes(page.recipes);
        setNext(page.next);
        setRecipesFailure(null);
        setLoadingMore(false);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        setRecipesFailure(err);
        setLoadingMore(false);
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
        setRecipesFailure(null);
        setLoadingMore(false);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        setRecipesFailure(err);
        setLoadingMore(false);
      }
    );
  };

  useEffect(() => {
    if (opened !== '') load();
    find();
    return () => clearTimeout(timer.current);
  }, []);

  const search = (typed: string) => {
    const asked = typed.trim();
    if (asked === q.current) return;
    q.current = asked;
    clearTimeout(timer.current);
    timer.current = setTimeout(find, SEARCH_DELAY_MS);
  };

  const add = (recipe: RecipeSummary) => {
    if (busy) return;
    setChosen((now) =>
      now.length >= MAX_RECIPES || now.some((one) => one.id === recipe.id) ? now : [...now, recipe]
    );
  };

  // What the form last asked a screen for: the recipe it makes is picked.
  const lacking = useRef('');

  /** Opens the screen a recipe the dish lacks is written or imported on. */
  const lack = (bundle: 'recipe-edit' | 'recipe-import') => {
    if (busy) return;
    lacking.current = asking();
    void push(bundle, { for: lacking.current });
  };

  // Back in front: the recipe that screen made, when it made one, is
  // picked, last.
  useShown(() => {
    if (lacking.current === '') return;
    void takeOver(lacking.current).then((recipe) => {
      if (recipe) add(recipe);
    });
  });

  const takeOut = (recipe: RecipeSummary) => {
    if (busy) return;
    setChosen((now) => now.filter((one) => one.id !== recipe.id));
  };

  /** Serves `recipe` one place earlier (`by` -1) or later (1). */
  const move = (recipe: RecipeSummary, by: -1 | 1) => {
    if (busy) return;
    setChosen((now) => {
      const from = now.findIndex((one) => one.id === recipe.id);
      const to = from + by;
      if (from < 0 || to < 0 || to >= now.length) return now;
      const moved = [...now];
      moved[from] = now[to]!;
      moved[to] = now[from]!;
      return moved;
    });
  };

  const save = async () => {
    if (saving.current) return;
    saving.current = true;
    setBusy(true);
    setFailure(null);
    const body = { name: name.current, recipe_ids: chosen.map((recipe) => recipe.id) };
    sent.current = body.recipe_ids;
    try {
      if (opened === '') {
        const plat = await createPlat(body);
        await noteChange('plats');
        // The dish just composed takes the place of the form.
        await replace('dish', { id: plat.id }).catch(back);
      } else {
        await editPlat(opened, body);
        await noteChange('plats');
        // Opened from the dish, which is under this screen: back to it.
        back();
      }
    } catch (err) {
      setFailure(err);
      saving.current = false;
      setBusy(false);
    }
  };

  /** What the api refused of `recipe` as one of the dish: it is no longer the user's. */
  const refusal = (recipe: RecipeSummary): string | undefined => {
    const index = sent.current.indexOf(recipe.id);
    return index < 0 ? undefined : fieldMessage(failure, `recipe_ids[${index}]`);
  };

  const others = recipes?.filter((recipe) => !chosen.some((one) => one.id === recipe.id));
  // Nothing to compose a dish of: no recipe at all, searched for or not.
  const noRecipe =
    recipes !== null && recipes.length === 0 && searched === '' && chosen.length === 0;
  const full = chosen.length >= MAX_RECIPES;
  const composition = fieldMessage(failure, 'recipe_ids');

  return (
    <Screen>
      <scroll-view className="page__scroll" scroll-orientation="vertical">
        <view className="content">
          <BackLink id="compose-back" label={t('common.cancel')} />
          <text id="compose-title" className="h1">
            {t(opened === '' ? 'dish.new.title' : 'dish.edit.title')}
          </text>
          {failure !== null && (
            <text id="compose-error" className="notice notice--error">
              {errorMessage(failure)}
            </text>
          )}
          {!ready && failure !== null && (
            <Button id="compose-retry" kind="quiet" label={t('common.retry')} onTap={load} />
          )}
          {ready && (
            <>
              <TextField
                id="compose-name"
                label={t('dish.name')}
                value={name.current}
                onChange={(value) => (name.current = value)}
                maxlength={200}
                error={fieldMessage(failure, 'name')}
              />

              <text className="h2">{t('dish.chosen')}</text>
              <text className="muted">{t('dish.chosen.hint')}</text>
              {composition !== undefined && (
                <text id="compose-chosen-error" className="field__error">
                  {composition}
                </text>
              )}
              {chosen.length === 0 ? (
                <text id="compose-chosen-none" className="muted">
                  {t(noRecipe ? 'dish.no_recipe_yet' : 'dish.chosen.none')}
                </text>
              ) : (
                <view id="compose-chosen" className="card">
                  {chosen.map((recipe, index) => {
                    const refused = refusal(recipe);
                    const first = index === 0;
                    const last = index === chosen.length - 1;
                    return (
                      <view
                        key={recipe.id}
                        className={first ? 'compose__row' : 'compose__row row--divided'}
                      >
                        <view className="row">
                          <text className="body compose__title" text-maxline="2">
                            {recipe.title}
                          </text>
                          <text
                            id={`compose-chosen-${index}-up`}
                            className={
                              first ? 'compose__control compose__control--off' : 'compose__control'
                            }
                            accessibility-element={!first}
                            accessibility-label={t('dish.move_up', { title: recipe.title })}
                            accessibility-traits="button"
                            bindtap={first ? undefined : () => move(recipe, -1)}
                          >
                            ↑
                          </text>
                          <text
                            id={`compose-chosen-${index}-down`}
                            className={
                              last ? 'compose__control compose__control--off' : 'compose__control'
                            }
                            accessibility-element={!last}
                            accessibility-label={t('dish.move_down', { title: recipe.title })}
                            accessibility-traits="button"
                            bindtap={last ? undefined : () => move(recipe, 1)}
                          >
                            ↓
                          </text>
                          <text
                            id={`compose-chosen-${index}-remove`}
                            className="compose__control"
                            accessibility-element={true}
                            accessibility-label={t('dish.remove', { title: recipe.title })}
                            accessibility-traits="button"
                            bindtap={() => takeOut(recipe)}
                          >
                            ×
                          </text>
                        </view>
                        {refused !== undefined && (
                          <text className="field__error compose__refusal">{refused}</text>
                        )}
                      </view>
                    );
                  })}
                </view>
              )}

              {!noRecipe && (
                <>
                  <text className="h2">{t('dish.others')}</text>
                  {full ? (
                    <text id="compose-full" className="muted">
                      {t('dish.chosen.full', { count: MAX_RECIPES })}
                    </text>
                  ) : (
                    <>
                      <text className="muted">{t('dish.others.hint')}</text>
                      <TextField
                        id="compose-search"
                        label={t('recipes.search')}
                        bare={true}
                        placeholder={t('recipes.search')}
                        value=""
                        onChange={search}
                        maxlength={100}
                        confirmType="search"
                        onConfirm={find}
                      />
                      {recipesFailure !== null && (
                        <view className="failure">
                          <text id="compose-recipes-error" className="notice notice--error">
                            {errorMessage(recipesFailure)}
                          </text>
                          <Button
                            id="compose-recipes-retry"
                            kind="quiet"
                            label={t('common.retry')}
                            onTap={find}
                          />
                        </view>
                      )}
                      {others !== undefined && others.length === 0 && recipesFailure === null && (
                        <text id="compose-others-none" className="muted">
                          {t('dish.others.none')}
                        </text>
                      )}
                      {others !== undefined && others.length > 0 && (
                        <view id="compose-others" className="card">
                          {others.map((recipe, index) => (
                            <view
                              key={recipe.id}
                              id={`compose-add-${recipe.id}`}
                              className={index === 0 ? 'row' : 'row row--divided'}
                              accessibility-element={true}
                              accessibility-label={t('dish.add', { title: recipe.title })}
                              accessibility-traits="button"
                              bindtap={() => add(recipe)}
                            >
                              <text className="body compose__title" text-maxline="2">
                                {recipe.title}
                              </text>
                              <text className="compose__add">+</text>
                            </view>
                          ))}
                        </view>
                      )}
                      {next !== undefined && (
                        <Button
                          id="compose-more"
                          kind="quiet"
                          label={t('dish.others.more')}
                          onTap={more}
                          disabled={loadingMore}
                        />
                      )}
                    </>
                  )}
                </>
              )}

              {!full && (
                <view id="compose-lacking" className="compose__lacking">
                  <text className="muted">{t('dish.lacking')}</text>
                  <Button
                    id="compose-write"
                    kind="quiet"
                    label={t('recipes.new')}
                    onTap={() => lack('recipe-edit')}
                    disabled={busy}
                  />
                  <Button
                    id="compose-import"
                    kind="quiet"
                    label={t('dish.lacking.import')}
                    onTap={() => lack('recipe-import')}
                    disabled={busy}
                  />
                </view>
              )}

              <Button
                id="compose-save"
                label={t(busy ? 'dish.saving' : 'dish.save')}
                onTap={() => void save()}
                disabled={busy}
              />
            </>
          )}
        </view>
      </scroll-view>
    </Screen>
  );
}
