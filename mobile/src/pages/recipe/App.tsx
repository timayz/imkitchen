import { useEffect, useRef, useState } from '@lynx-js/react';

import { ApiError, NetworkError, errorMessage } from '../../lib/api/client.js';
import {
  type Recipe,
  deleteRecipe,
  getRecipe,
  imageUrl,
  summaryOf,
} from '../../lib/api/recipes.js';
import { noteChange } from '../../lib/changes.js';
import {
  type Reading,
  cookingOf,
  forgetRecipe,
  keepReading,
  keepRecipe,
  keptRecipe,
  readingOf,
} from '../../lib/cooking.js';
import { type MessageKey, t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { back, pageParams, push } from '../../lib/nav.js';
import { ingredientAmount } from '../../lib/recipe-text.js';
import { AddToList } from '../../ui/AddToList.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { InDishes } from '../../ui/InDishes.js';
import { Loading } from '../../ui/Loading.js';
import { Screen } from '../../ui/Screen.js';
import { Uses, usedBy } from '../../ui/Uses.js';
import './App.css';

/** Its times, when it says them, and who it feeds. */
function facts(recipe: Recipe): [MessageKey, string][] {
  const rows: [MessageKey, string][] = [];
  if (recipe.prep_minutes > 0) {
    rows.push(['recipe.prep', t('recipe.minutes', { minutes: recipe.prep_minutes })]);
  }
  if (recipe.cook_minutes > 0) {
    rows.push(['recipe.cook', t('recipe.minutes', { minutes: recipe.cook_minutes })]);
  }
  rows.push(['recipe.servings', String(recipe.servings)]);
  return rows;
}

/** How long the page waits after the last scroll before it keeps where it is. */
const KEEP_MS = 300;
/** How long the page takes to be laid out where it was left. */
const RESTORED_MS = 400;

/**
 * A recipe of the user, all it says: `recipe.lynx.bundle`, opened with its
 * `id`. Imported or written, it reads the same, and is put on the list,
 * made part of a dish (`ui/InDishes.tsx`), rewritten and deleted the same
 * way.
 *
 * It is read from a step away, the phone against the tiles: its picture
 * large, its title, then its ingredients and its steps in a text that is
 * read at arm's length, each step with how much it takes of what it names.
 *
 * What is read is kept on the device (`lib/cooking.ts`): the recipe is
 * shown as it was last read at once, then as the api says it, and without
 * a connection as it was last read alone, to be cooked. So is
 * where the user is on the page: how far down, and the step they tapped to
 * say they are at it. The page opens there again once the phone was locked,
 * the app left, or closed by the system meanwhile.
 */
export function App() {
  const id = pageParams().id ?? '';
  // `undefined` until the api answered.
  const [recipe, setRecipe] = useState<Recipe | undefined>(undefined);
  const [failure, setFailure] = useState<unknown>(null);
  // Whether the user left it while cooking it.
  const [cooking, setCooking] = useState(false);
  // Whether deleting was asked for, and is to be confirmed.
  const [deleting, setDeleting] = useState(false);
  const [busy, setBusy] = useState(false);
  const turn = useRef(0);
  // Told apart from `busy`, which only changes with the next render.
  const removing = useRef(false);
  // Where the user was on the page; `undefined` until the device said.
  const [reading, setReading] = useState<Reading | null | undefined>(undefined);
  // Where they are now, kept a moment after the page stopped moving.
  const at = useRef<Reading>({ offset: 0 });
  const keeping = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const restored = useRef(false);
  // How far down the page was left: where it opens.
  const from = useRef(0);

  const load = () => {
    const asked = ++turn.current;
    void cookingOf(id).then((left) => setCooking(left !== null));
    getRecipe(id).then(
      (read) => {
        if (asked !== turn.current) return;
        setRecipe(read);
        setFailure(null);
        void keepRecipe(read);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        setFailure(err);
        if (err instanceof ApiError && err.status === 404) void forgetRecipe(id);
      }
    );
  };

  useEffect(() => {
    void readingOf(id).then((left) => {
      if (left) at.current = left;
      from.current = left?.offset ?? 0;
      setReading(left);
    });
    // What the device keeps is shown at once, until the api answers.
    void keptRecipe(id).then((read) => {
      if (read) setRecipe((had) => had ?? read);
    });
    load();
    return () => clearTimeout(keeping.current);
  }, []);

  // The page is as long as its recipe once it is drawn: it is laid out
  // where it was left then (`initial-scroll-offset`, which the host reads
  // when the scroll-view is first laid out: the one that holds the recipe
  // is another than the one that waited for it). What the page says of
  // where it is counts a moment later, once it is there.
  const drawn = recipe !== undefined && reading !== undefined;
  useEffect(() => {
    if (!drawn || restored.current) return;
    const timer = setTimeout(() => (restored.current = true), RESTORED_MS);
    return () => clearTimeout(timer);
  }, [drawn]);

  const keepLater = () => {
    clearTimeout(keeping.current);
    keeping.current = setTimeout(() => void keepReading(id, at.current), KEEP_MS);
  };

  const scrolled = (offset: number) => {
    // Until the page is back where it was left, what it says is not where
    // the user is.
    if (!restored.current) return;
    at.current = { ...at.current, offset: Math.max(Math.round(offset), 0) };
    keepLater();
  };

  /** Says the user is at `step`, or no longer says so when they already were. */
  const mark = (step: number) => {
    const next = at.current.step === step ? undefined : step;
    at.current = { ...at.current, step: next };
    setReading({ ...at.current });
    void keepReading(id, at.current);
  };
  // Back from the form: the recipe as it was just rewritten. Back from
  // cooking it: whether it still is.
  useShown(load);

  const remove = async () => {
    if (removing.current) return;
    removing.current = true;
    setBusy(true);
    setFailure(null);
    try {
      await deleteRecipe(id);
      await forgetRecipe(id);
      await noteChange('recipes');
      back();
    } catch (err) {
      setFailure(err);
      removing.current = false;
      setBusy(false);
    }
  };

  // Deleted from another device: there is nothing left to show.
  const gone = failure instanceof ApiError && failure.status === 404;

  const marked = reading?.step;
  // Without a connection, the recipe as it was last read is enough.
  const offline = failure instanceof NetworkError && !failure.command && recipe !== undefined;

  return (
    <Screen>
      <scroll-view
        key={drawn ? 'read' : 'wait'}
        id="recipe-scroll"
        className="page__scroll"
        scroll-orientation="vertical"
        initial-scroll-offset={drawn ? from.current : 0}
        bindscroll={(event) => scrolled(event.detail.scrollTop)}
      >
        <view className="recipe__top">
          <BackLink id="recipe-back" />
        </view>
        {/* The picture first, large, from edge to edge. */}
        {recipe?.image && !gone && (
          <image
            id="recipe-image"
            className="recipe__photo"
            src={imageUrl(recipe.image.large)}
            mode="aspectFill"
          />
        )}
        <view className="content">
          {failure !== null && (
            <text
              id="recipe-error"
              className={offline ? 'notice notice--quiet' : 'notice notice--error'}
            >
              {offline ? t('offline.kept') : errorMessage(failure)}
            </text>
          )}
          {failure !== null && recipe === undefined && !gone && (
            <Button id="recipe-retry" kind="quiet" label={t('common.retry')} onTap={load} />
          )}
          {failure === null && recipe === undefined && <Loading id="recipe-loading" kind="page" />}
          {recipe !== undefined && !gone && (
            <>
              <text id="recipe-title" className="recipe__title">
                {recipe.title}
              </text>
              {recipe.description && <text className="recipe__lead">{recipe.description}</text>}
              <view className="recipe__facts">
                {facts(recipe).map(([label, value]) => (
                  <view key={label} className="recipe__fact">
                    <text className="recipe__fact-label">{t(label)}</text>
                    <text className="recipe__fact-value">{value}</text>
                  </view>
                ))}
              </view>
              {recipe.instructions.length > 0 && (
                <Button
                  id="recipe-cook"
                  kind="sun"
                  label={t(cooking ? 'cook.resume' : 'cook.start')}
                  onTap={() => void push('cook', { id })}
                />
              )}
              <AddToList
                id="recipe"
                meal={{ recipe_id: id }}
                shown={{ recipe: summaryOf(recipe) }}
              />
              {/* Without a connection there is nothing to make a dish with. */}
              {!offline && <InDishes recipe={recipe} />}

              <text className="h2">{t('recipe.ingredients')}</text>
              {recipe.ingredients.length === 0 ? (
                <text id="recipe-no-ingredient" className="muted">
                  {t('recipe.no_ingredient')}
                </text>
              ) : (
                <view id="recipe-ingredients" className="recipe__ingredients">
                  {recipe.ingredients.map((ingredient, index) => (
                    <view
                      key={index}
                      className={
                        index > 0
                          ? 'recipe__ingredient recipe__ingredient--divided'
                          : 'recipe__ingredient'
                      }
                    >
                      <text className="recipe__amount">{ingredientAmount(ingredient)}</text>
                      <view className="recipe__named">
                        <text className="recipe__name">{ingredient.name}</text>
                        {ingredient.note !== undefined && (
                          <text className="muted">{ingredient.note}</text>
                        )}
                      </view>
                    </view>
                  ))}
                </view>
              )}

              <text className="h2">{t('recipe.instructions')}</text>
              {recipe.instructions.length === 0 ? (
                <text id="recipe-no-step" className="muted">
                  {t('cook.no_step')}
                </text>
              ) : (
                <view id="recipe-instructions" className="recipe__steps">
                  {recipe.instructions.map((step, index) => (
                    // Tapped, a step is where the user is: found again at a
                    // glance, and when the page is opened again.
                    <view
                      key={index}
                      id={`recipe-step-${index}`}
                      className={
                        marked === index ? 'recipe__step recipe__step--at' : 'recipe__step'
                      }
                      accessibility-element={true}
                      accessibility-label={`${index + 1}. ${step.text}`}
                      accessibility-traits="button"
                      bindtap={() => mark(index)}
                    >
                      <text className="recipe__number">{String(index + 1)}</text>
                      <view className="recipe__step-body">
                        {marked === index && (
                          <text id="recipe-here" className="label">
                            {t('recipe.here')}
                          </text>
                        )}
                        {step.image && (
                          <image
                            id={`recipe-step-${index}-image`}
                            className="recipe__step-photo"
                            src={imageUrl(step.image.large)}
                            mode="aspectFill"
                          />
                        )}
                        <text className="recipe__text">{step.text}</text>
                        <Uses
                          id={`recipe-step-${index}-uses`}
                          ingredients={usedBy(step, recipe.ingredients)}
                        />
                        {step.timer_minutes !== undefined && (
                          <text className="small">
                            {t('recipe.timer', { minutes: step.timer_minutes })}
                          </text>
                        )}
                      </view>
                    </view>
                  ))}
                </view>
              )}

              <Button
                id="recipe-edit"
                kind={recipe.instructions.length > 0 ? 'quiet' : 'primary'}
                label={t('recipe.edit')}
                onTap={() => void push('recipe-edit', { id })}
              />
              {deleting ? (
                <view className="card recipe__delete">
                  <text className="body">{t('recipe.delete.warning')}</text>
                  <Button
                    id="recipe-delete-confirm"
                    kind="danger"
                    label={t('recipe.delete.confirm')}
                    onTap={() => void remove()}
                    disabled={busy}
                  />
                  <Button
                    id="recipe-delete-cancel"
                    kind="quiet"
                    label={t('common.cancel')}
                    onTap={() => setDeleting(false)}
                    disabled={busy}
                  />
                </view>
              ) : (
                <Button
                  id="recipe-delete"
                  kind="quiet"
                  label={t('recipe.delete')}
                  onTap={() => setDeleting(true)}
                />
              )}
            </>
          )}
        </view>
      </scroll-view>
    </Screen>
  );
}
