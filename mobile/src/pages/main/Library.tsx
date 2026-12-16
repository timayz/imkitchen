import { useState } from '@lynx-js/react';

import { t } from '../../lib/i18n/index.js';
import { push } from '../../lib/nav.js';
import { Button } from '../../ui/Button.js';
import { Dishes } from './Dishes.js';
import { Recipes } from './Recipes.js';
import type { TabProps } from './tab.js';
import './Library.css';

// What the tab shows: the dishes, or every recipe.
const SHOWS = ['dishes', 'recipes'] as const;

type Show = (typeof SHOWS)[number];

/**
 * The Dishes tab: the dishes of the user, and their recipes, which are
 * there to make dishes of. It opens on the dishes, with the recipes that
 * are in none above them (`Dishes.tsx`); a switch shows every recipe in
 * their place (`Recipes.tsx`), to find one whatever dishes it is part of.
 * One button adds whatever is added: a dish, a recipe written, a recipe
 * imported, each on a screen of its own, pushed on top.
 *
 * Like the tabs of the shell, what was shown stays as it was left while the
 * other is, and asks the api nothing meanwhile.
 */
export function Library({ active = true, above }: TabProps) {
  const [show, setShow] = useState<Show>('dishes');
  // What was shown, and is kept as it was left.
  const [opened, setOpened] = useState<Show[]>(['dishes']);
  // Whether what to add is being asked.
  const [adding, setAdding] = useState(false);

  const select = (key: Show) => {
    setShow(key);
    setOpened((had) => (had.includes(key) ? had : [...had, key]));
  };

  const add = (bundle: 'dish-edit' | 'recipe-edit' | 'recipe-import') => {
    setAdding(false);
    void push(bundle);
  };

  /** What is above the dishes and above the recipes alike; `key` names its parts. */
  const head = (key: Show) => (
    <>
      {above}
      {adding ? (
        <view id={`${key}-add-card`} className="card library__add">
          <Button id={`${key}-add-dish`} label={t('dishes.new')} onTap={() => add('dish-edit')} />
          <Button
            id={`${key}-add-recipe`}
            kind="quiet"
            label={t('recipes.new')}
            onTap={() => add('recipe-edit')}
          />
          <Button
            id={`${key}-add-import`}
            kind="quiet"
            label={t('recipes.import')}
            onTap={() => add('recipe-import')}
          />
          <Button
            id={`${key}-add-cancel`}
            kind="quiet"
            label={t('common.cancel')}
            onTap={() => setAdding(false)}
          />
        </view>
      ) : (
        <Button id={`${key}-add`} label={t('library.add')} onTap={() => setAdding(true)} />
      )}
      <view className="switch">
        {SHOWS.map((one) => (
          <view
            key={one}
            id={`${key}-show-${one}`}
            className={one === show ? 'switch__option switch__option--on' : 'switch__option'}
            accessibility-element={true}
            accessibility-label={t(`library.show.${one}`)}
            accessibility-traits="button"
            bindtap={() => select(one)}
          >
            <text className={one === show ? 'switch__label switch__label--on' : 'switch__label'}>
              {t(`library.show.${one}`)}
            </text>
          </view>
        ))}
      </view>
    </>
  );

  const shown = (key: Show) => ({ active: active && key === show, above: head(key) });

  return (
    <view className="library">
      {SHOWS.filter((key) => opened.includes(key)).map((key) => (
        <view
          key={key}
          id={`library-${key}`}
          className={key === show ? 'shell__tab' : 'shell__tab shell__tab--away'}
        >
          {key === 'dishes' ? (
            <Dishes {...shown(key)} onRecipes={() => select('recipes')} />
          ) : (
            <Recipes {...shown(key)} />
          )}
        </view>
      ))}
    </view>
  );
}
