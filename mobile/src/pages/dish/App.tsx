import { useEffect, useRef, useState } from '@lynx-js/react';

import { ApiError, NetworkError, errorMessage } from '../../lib/api/client.js';
import type { List } from '../../lib/api/list.js';
import { type Plat, type PlatPage, getPlat } from '../../lib/api/plats.js';
import { t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { back, pageParams, push } from '../../lib/nav.js';
import { keepRead, keptRead } from '../../lib/reads.js';
import { say } from '../../lib/writes.js';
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
 *
 * It is kept on the device as the api last said it (`lib/reads.ts`): shown
 * at once, then as the api says it, and alone when the api cannot be
 * reached. Deleted without a connection, it is gone at once and the api
 * told later (`lib/writes.ts`).
 */

/** The dish as the device keeps it: read here, or with the dishes or the list. */
async function keptPlat(id: string): Promise<Plat | null> {
  const [read, page, list] = await Promise.all([
    keptRead<Plat>(`plat.${id}`),
    keptRead<PlatPage>('plats'),
    keptRead<List>('list'),
  ]);
  return (
    read ??
    page?.plats?.find((plat) => plat.id === id) ??
    list?.entries?.find((entry) => entry.plat?.id === id)?.plat ??
    null
  );
}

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
        void keepRead(`plat.${id}`, read);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        setFailure(err);
      }
    );
  };

  useEffect(() => {
    // What the device keeps is shown at once, until the api answers.
    void keptPlat(id).then((read) => {
      if (read) setPlat((had) => had ?? read);
    });
    load();
  }, []);
  // Back from the form, or from one of its recipes: the dish as it was just
  // recomposed, without the recipe that was just deleted.
  useShown(load);

  const remove = async () => {
    if (removing.current) return;
    removing.current = true;
    setBusy(true);
    setFailure(null);
    try {
      // `say` leaves the mark the dishes are read again by.
      await say({ kind: 'plat.delete', id });
      back();
    } catch (err) {
      setFailure(err);
      removing.current = false;
      setBusy(false);
    }
  };

  // Deleted from another device: there is nothing left to show.
  const gone = failure instanceof ApiError && failure.status === 404;
  // Without a connection, the dish as it was last read is enough.
  const offline = failure instanceof NetworkError && !failure.command && plat !== undefined;

  return (
    <Screen>
      <scroll-view className="page__scroll" scroll-orientation="vertical">
        <view className="content">
          <BackLink id="dish-back" />
          {failure !== null && (
            <text
              id="dish-error"
              className={offline ? 'notice notice--quiet' : 'notice notice--error'}
            >
              {offline ? t('offline.kept') : errorMessage(failure)}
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
              {plat.recipes.length > 0 && (
                <AddToList id="dish" meal={{ plat_id: id }} shown={{ plat }} />
              )}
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
