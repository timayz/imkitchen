import { useEffect, useRef, useState } from '@lynx-js/react';

import { errorMessage } from '../../lib/api/client.js';
import { type Plat, createPlat } from '../../lib/api/plats.js';
import { type RecipePage, type RecipeSummary, listRecipes } from '../../lib/api/recipes.js';
import { noteChange } from '../../lib/changes.js';
import { t } from '../../lib/i18n/index.js';
import { push } from '../../lib/nav.js';
import { Button } from '../../ui/Button.js';
import './Apart.css';

/** How many of them are shown until the others are asked for. */
const SHOWN = 3;

export interface ApartProps {
  /** What the dishes were searched for: the recipes are searched the same. */
  q: string;
  /** Changes each time the dishes were read: the recipes are read again. */
  turn: number;
  /** A dish was made of one of them, as the api answered it. */
  onMade: (plat: Plat) => void;
  /** Every recipe is asked for. */
  onAll: () => void;
}

/**
 * The recipes of the user that are in no dish, above their dishes: a
 * generated list draws from the dishes, so these never come up. Each is a
 * tap from being a dish, one it is alone in, named after it. A few are
 * shown, the first page of them once more are asked for, and all the
 * recipes lead to the rest.
 *
 * It is the api that tells them apart, a moment behind its commands: a
 * recipe a dish was just made of here is left out until it says so. Nothing
 * is shown of them while the api cannot be reached.
 */
export function Apart({ q, turn, onMade, onAll }: ApartProps) {
  // `null` until the api said them.
  const [page, setPage] = useState<RecipePage | null>(null);
  const [all, setAll] = useState(false);
  // The recipes a dish was made of here, which the api may still say apart.
  const [made, setMade] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  // Told apart from `busy`, which only changes with the next render: a
  // recipe must not be made a dish of twice.
  const making = useRef(false);
  const [failure, setFailure] = useState<unknown>(null);
  // Only the last thing asked is shown.
  const asked = useRef(0);

  useEffect(() => {
    const mine = ++asked.current;
    listRecipes({ q, in_plat: false }).then(
      (read) => {
        if (mine !== asked.current || !Array.isArray(read?.recipes)) return;
        setPage(read);
      },
      // Without them the dishes are still the dishes.
      () => {}
    );
  }, [q, turn]);

  const make = async (recipe: RecipeSummary) => {
    if (making.current) return;
    making.current = true;
    setBusy(true);
    setFailure(null);
    try {
      const plat = await createPlat({ name: recipe.title, recipe_ids: [recipe.id] });
      setMade((had) => [...had, recipe.id]);
      await noteChange('plats');
      onMade(plat);
    } catch (err) {
      setFailure(err);
    }
    making.current = false;
    setBusy(false);
  };

  const recipes = (page?.recipes ?? []).filter((recipe) => !made.includes(recipe.id));
  if (recipes.length === 0) return null;
  const shown = all ? recipes : recipes.slice(0, SHOWN);
  const hidden = recipes.length - shown.length;

  return (
    <view id="dishes-apart" className="apart">
      <text className="apart__title">{t('dishes.apart.title')}</text>
      <text className="apart__text">{t('dishes.apart.text')}</text>
      {failure !== null && (
        <text id="dishes-apart-error" className="notice notice--error">
          {errorMessage(failure)}
        </text>
      )}
      {shown.map((recipe) => (
        <view key={recipe.id} className="apart__row">
          <view
            id={`dishes-apart-${recipe.id}`}
            className="apart__name"
            accessibility-element={true}
            accessibility-label={recipe.title}
            accessibility-traits="button"
            bindtap={() => void push('recipe', { id: recipe.id })}
          >
            <text className="body" text-maxline="2">
              {recipe.title}
            </text>
          </view>
          <Button
            id={`dishes-apart-make-${recipe.id}`}
            kind="quiet"
            label={t('recipe.make_dish')}
            onTap={() => void make(recipe)}
            disabled={busy}
          />
        </view>
      ))}
      {hidden > 0 && (
        <Button
          id="dishes-apart-more"
          kind="quiet"
          label={t('dishes.apart.more', { count: hidden })}
          onTap={() => setAll(true)}
        />
      )}
      {hidden === 0 && page?.next !== undefined && (
        <Button id="dishes-apart-all" kind="quiet" label={t('dishes.apart.all')} onTap={onAll} />
      )}
    </view>
  );
}
