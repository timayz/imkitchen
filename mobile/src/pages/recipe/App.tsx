import { useEffect, useRef, useState } from '@lynx-js/react';

import { ApiError, NetworkError, errorMessage } from '../../lib/api/client.js';
import { type Recipe, deleteRecipe, getRecipe, imageUrl } from '../../lib/api/recipes.js';
import { noteChange } from '../../lib/changes.js';
import { cookingOf, forgetRecipe, keepRecipe, keptRecipe } from '../../lib/cooking.js';
import { type MessageKey, t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { back, pageParams, push } from '../../lib/nav.js';
import { ingredientAmount } from '../../lib/recipe-text.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { Screen } from '../../ui/Screen.js';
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

/**
 * A recipe of the user, all it says: `recipe.lynx.bundle`, opened with its
 * `id`. Imported or written, it reads the same, and is rewritten and deleted
 * the same way.
 *
 * What is read is kept on the device (`lib/cooking.ts`): without a
 * connection the recipe is shown as it was last read, to be cooked.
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
        if (!(err instanceof NetworkError)) return;
        void keptRecipe(id).then((read) => {
          if (asked === turn.current && read) setRecipe((had) => had ?? read);
        });
      }
    );
  };

  useEffect(load, []);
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

  return (
    <Screen>
      <scroll-view className="page__scroll" scroll-orientation="vertical">
        <view className="content">
          <BackLink id="recipe-back" />
          {failure !== null && (
            <text id="recipe-error" className="notice notice--error">
              {errorMessage(failure)}
            </text>
          )}
          {failure !== null && recipe === undefined && !gone && (
            <Button id="recipe-retry" kind="quiet" label={t('common.retry')} onTap={load} />
          )}
          {recipe !== undefined && !gone && (
            <>
              {recipe.image && (
                <image
                  id="recipe-image"
                  className="recipe__image"
                  src={imageUrl(recipe.image.large)}
                  mode="aspectFill"
                />
              )}
              <text id="recipe-title" className="h1">
                {recipe.title}
              </text>
              {recipe.description && <text className="body">{recipe.description}</text>}
              {recipe.instructions.length > 0 && (
                <Button
                  id="recipe-cook"
                  label={t(cooking ? 'cook.resume' : 'cook.start')}
                  onTap={() => void push('cook', { id })}
                />
              )}
              <view className="card">
                {facts(recipe).map(([label, value], index) => (
                  <view key={label} className={index === 0 ? 'row' : 'row row--divided'}>
                    <text className="body">{t(label)}</text>
                    <text className="muted">{value}</text>
                  </view>
                ))}
              </view>

              {recipe.ingredients.length > 0 && (
                <>
                  <text className="h2">{t('recipe.ingredients')}</text>
                  <view id="recipe-ingredients" className="card">
                    {recipe.ingredients.map((ingredient, index) => (
                      <view key={index} className={index === 0 ? 'row' : 'row row--divided'}>
                        <text className="body recipe__ingredient">{ingredient.name}</text>
                        <text className="muted">{ingredientAmount(ingredient)}</text>
                      </view>
                    ))}
                  </view>
                </>
              )}

              {recipe.instructions.length > 0 && (
                <>
                  <text className="h2">{t('recipe.instructions')}</text>
                  <view id="recipe-instructions" className="recipe__steps">
                    {recipe.instructions.map((step, index) => (
                      <view key={index} className="recipe__step">
                        <text className="recipe__step-number">{String(index + 1)}</text>
                        <view className="recipe__step-body">
                          <text className="body">{step.text}</text>
                          {step.timer_minutes !== undefined && (
                            <text className="muted">
                              {t('recipe.timer', { minutes: step.timer_minutes })}
                            </text>
                          )}
                        </view>
                      </view>
                    ))}
                  </view>
                </>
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
