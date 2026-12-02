import { useRef, useState } from '@lynx-js/react';

import { errorMessage, fieldMessage } from '../lib/api/client.js';
import { type Plat, addRecipeToPlat, createPlat, listPlats } from '../lib/api/plats.js';
import type { PlatName, Recipe } from '../lib/api/recipes.js';
import { noteChange } from '../lib/changes.js';
import { t } from '../lib/i18n/index.js';
import { push } from '../lib/nav.js';
import { Button } from './Button.js';
import './InDishes.css';

export interface InDishesProps {
  /** The recipe the screen shows, as the api last said it. */
  recipe: Pick<Recipe, 'id' | 'title' | 'plats'>;
}

/**
 * The dishes the recipe a screen shows is part of, each opened on a screen
 * of its own, and what makes it part of one: a generated list draws from
 * the dishes, so a recipe that is in none becomes one in one tap, a dish it
 * is alone in, named after it. It joins a dish that exists the same way,
 * picked among those of the user, served last.
 *
 * Both take the api: nothing waits here. What it says of the dishes of the
 * recipe is a moment behind, so those joined from this screen are named
 * with them until it does.
 *
 * The dishes are another bundle: a mark tells them to read again.
 */
export function InDishes({ recipe }: InDishesProps) {
  // The dishes it joined from here, which the api may not say yet.
  const [joined, setJoined] = useState<PlatName[]>([]);
  // The one it just joined, to say so.
  const [done, setDone] = useState<PlatName | null>(null);
  // Whether a dish to add it to is being picked.
  const [picking, setPicking] = useState(false);
  // The dishes of the user read so far; `undefined` until the api answered.
  const [dishes, setDishes] = useState<Plat[] | undefined>(undefined);
  const [next, setNext] = useState<string | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  // Told apart from `busy`, which only changes with the next render: a
  // recipe must not be made a dish of twice.
  const working = useRef(false);
  const [failure, setFailure] = useState<unknown>(null);

  // Kept by a version that did not read them: nothing is known.
  if (recipe.plats === undefined) return null;
  const said = recipe.plats;
  const holding = [...said, ...joined.filter((dish) => !said.some((one) => one.id === dish.id))];
  const others = (dishes ?? []).filter(
    (dish) =>
      !holding.some((one) => one.id === dish.id) &&
      !dish.recipes.some((one) => one.id === recipe.id)
  );

  /** Makes the recipe part of the dish `join` answers. */
  const act = async (join: () => Promise<PlatName>) => {
    if (working.current) return;
    working.current = true;
    setBusy(true);
    setFailure(null);
    setDone(null);
    try {
      const dish = await join();
      setJoined((had) => [...had.filter((one) => one.id !== dish.id), dish]);
      setDone(dish);
      setPicking(false);
      await noteChange('plats');
    } catch (err) {
      setFailure(err);
    }
    working.current = false;
    setBusy(false);
  };

  const make = () =>
    act(async () => {
      const made = await createPlat({ name: recipe.title, recipe_ids: [recipe.id] });
      return { id: made.id, name: made.name };
    });

  const addTo = (dish: Plat) =>
    act(async () => {
      await addRecipeToPlat(dish.id, recipe.id);
      return { id: dish.id, name: dish.name };
    });

  /** Reads the dishes after those read so far, all of them anew without `after`. */
  const read = (after?: string) => {
    listPlats({ after }).then(
      (page) => {
        setDishes((had) => (after === undefined ? page.plats : [...(had ?? []), ...page.plats]));
        setNext(page.next);
      },
      (err: unknown) => setFailure(err)
    );
  };

  const pick = () => {
    setDone(null);
    setFailure(null);
    setDishes(undefined);
    setNext(undefined);
    setPicking(true);
    read();
  };

  const refused =
    failure === null ? undefined : (fieldMessage(failure, 'recipe_id') ?? errorMessage(failure));

  return (
    <view id="recipe-dishes" className="in-dishes">
      {holding.length === 0 ? (
        <>
          <text id="recipe-no-dish" className="muted">
            {t('recipe.no_dish')}
          </text>
          {!picking && (
            <Button
              id="recipe-make-dish"
              kind="quiet"
              label={t('recipe.make_dish')}
              onTap={() => void make()}
              disabled={busy}
            />
          )}
        </>
      ) : (
        <>
          <text className="small">{t('recipe.dishes')}</text>
          {holding.map((dish) => (
            <Button
              key={dish.id}
              id={`recipe-dish-${dish.id}`}
              kind="quiet"
              label={dish.name}
              onTap={() => void push('dish', { id: dish.id })}
            />
          ))}
        </>
      )}
      {done !== null && (
        <text id="recipe-dish-done" className="notice notice--done">
          {t('recipe.in_dish_now', { name: done.name })}
        </text>
      )}
      {refused !== undefined && (
        <text id="recipe-dish-error" className="notice notice--error">
          {refused}
        </text>
      )}
      {picking ? (
        <view id="recipe-dish-card" className="card in-dishes__card">
          <text className="label">{t('recipe.dish_pick')}</text>
          {others.map((dish) => (
            <Button
              key={dish.id}
              id={`recipe-dish-pick-${dish.id}`}
              kind="quiet"
              label={dish.name}
              onTap={() => void addTo(dish)}
              disabled={busy}
            />
          ))}
          {dishes !== undefined && others.length === 0 && next === undefined && (
            <text id="recipe-dish-none" className="muted">
              {t('recipe.no_other_dish')}
            </text>
          )}
          {next !== undefined && (
            <Button
              id="recipe-dish-more"
              kind="quiet"
              label={t('dishes.more')}
              onTap={() => read(next)}
              disabled={busy}
            />
          )}
          {holding.length > 0 && (
            <Button
              id="recipe-make-dish"
              kind="quiet"
              label={t('recipe.make_dish_new')}
              onTap={() => void make()}
              disabled={busy}
            />
          )}
          <Button
            id="recipe-dish-cancel"
            kind="quiet"
            label={t('common.cancel')}
            onTap={() => setPicking(false)}
            disabled={busy}
          />
        </view>
      ) : (
        <Button
          id="recipe-add-to-dish"
          kind="quiet"
          label={t('recipe.add_to_dish')}
          onTap={pick}
          disabled={busy}
        />
      )}
    </view>
  );
}
