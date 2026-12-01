import { useEffect, useRef, useState } from '@lynx-js/react';

import { ApiError, errorMessage } from '../../lib/api/client.js';
import { type Plat, deletePlat, getPlat } from '../../lib/api/plats.js';
import { noteChange } from '../../lib/changes.js';
import { t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { back, pageParams, push } from '../../lib/nav.js';
import { AddToList } from '../../ui/AddToList.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { RecipeCard } from '../../ui/RecipeCard.js';
import { Screen } from '../../ui/Screen.js';
import './App.css';

/**
 * A dish of the user: `dish.lynx.bundle`, opened with its `id`. Its name,
 * and the recipes it is composed of in the order they are served, each as
 * the recipe now stands and opened on a screen of its own. It is put on the
 * list from here, for so many people.
 */
export function App() {
  const id = pageParams().id ?? '';
  // `undefined` until the api answered.
  const [plat, setPlat] = useState<Plat | undefined>(undefined);
  const [failure, setFailure] = useState<unknown>(null);
  // Whether deleting was asked for, and is to be confirmed.
  const [deleting, setDeleting] = useState(false);
  const [busy, setBusy] = useState(false);
  const turn = useRef(0);
  // Told apart from `busy`, which only changes with the next render.
  const removing = useRef(false);

  const load = () => {
    const asked = ++turn.current;
    getPlat(id).then(
      (read) => {
        if (asked !== turn.current) return;
        setPlat(read);
        setFailure(null);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        setFailure(err);
      }
    );
  };

  useEffect(load, []);
  // Back from the form, or from one of its recipes: the dish as it was just
  // recomposed, without the recipe that was just deleted.
  useShown(load);

  const remove = async () => {
    if (removing.current) return;
    removing.current = true;
    setBusy(true);
    setFailure(null);
    try {
      await deletePlat(id);
      await noteChange('plats');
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
          <BackLink id="dish-back" />
          {failure !== null && (
            <text id="dish-error" className="notice notice--error">
              {errorMessage(failure)}
            </text>
          )}
          {failure !== null && plat === undefined && !gone && (
            <Button id="dish-retry" kind="quiet" label={t('common.retry')} onTap={load} />
          )}
          {plat !== undefined && !gone && (
            <>
              <text id="dish-name" className="h1">
                {plat.name}
              </text>

              <text className="h2">{t('dish.recipes')}</text>
              {plat.recipes.length === 0 && (
                <text id="dish-no-recipe" className="muted">
                  {t('dish.no_recipe')}
                </text>
              )}
              {plat.recipes.map((recipe) => (
                <RecipeCard
                  key={recipe.id}
                  recipe={recipe}
                  onTap={() => void push('recipe', { id: recipe.id })}
                />
              ))}

              {/* A dish made of nothing is no meal. */}
              {plat.recipes.length > 0 && <AddToList id="dish" meal={{ plat_id: id }} />}
              <Button
                id="dish-edit"
                label={t('dish.edit')}
                onTap={() => void push('dish-edit', { id })}
              />
              {deleting ? (
                <view className="card dish__delete">
                  <text className="body">{t('dish.delete.warning')}</text>
                  <Button
                    id="dish-delete-confirm"
                    kind="danger"
                    label={t('dish.delete.confirm')}
                    onTap={() => void remove()}
                    disabled={busy}
                  />
                  <Button
                    id="dish-delete-cancel"
                    kind="quiet"
                    label={t('common.cancel')}
                    onTap={() => setDeleting(false)}
                    disabled={busy}
                  />
                </view>
              ) : (
                <Button
                  id="dish-delete"
                  kind="quiet"
                  label={t('dish.delete')}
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
