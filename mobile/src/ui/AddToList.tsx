import { useRef, useState } from '@lynx-js/react';

import { errorMessage, fieldMessage } from '../lib/api/client.js';
import { type EntryBody, addEntry } from '../lib/api/list.js';
import { getSettings } from '../lib/api/settings.js';
import { noteChange } from '../lib/changes.js';
import { t } from '../lib/i18n/index.js';
import { whole } from '../lib/recipe-form.js';
import { Button } from './Button.js';
import { TextField } from './TextField.js';
import './AddToList.css';

export interface AddToListProps {
  /** Names its parts for the tests: `recipe` gives `recipe-list`. */
  id: string;
  /** The recipe or the dish the screen shows. */
  meal: Pick<EntryBody, 'recipe_id' | 'plat_id'>;
}

/**
 * What puts the recipe or the dish a screen shows on the list of the user,
 * after the meals it holds: a button, which asks for how many people it is
 * cooked, as many as their settings say until another number is typed, then
 * hands it to the api. What the api refuses is said under what was typed.
 *
 * The list is another bundle: a mark tells it to read again.
 */
export function AddToList({ id, meal }: AddToListProps) {
  // Whether adding was asked for, and for how many is to be said.
  const [asking, setAsking] = useState(false);
  // The field keeps its own text; it starts again once the settings said
  // for how many.
  const servings = useRef('');
  const [servingsTurn, setServingsTurn] = useState(0);
  const [busy, setBusy] = useState(false);
  // Told apart from `busy`, which only changes with the next render: a meal
  // must not be put on the list twice.
  const adding = useRef(false);
  const [added, setAdded] = useState(false);
  const [failure, setFailure] = useState<unknown>(null);

  const ask = () => {
    servings.current = '';
    setAdded(false);
    setFailure(null);
    setAsking(true);
    // Left blank when the settings cannot be read: the api goes by them.
    void getSettings().then(
      (settings) => {
        if (servings.current !== '') return;
        servings.current = String(settings.list.servings);
        setServingsTurn((turn) => turn + 1);
      },
      () => {}
    );
  };

  const add = async () => {
    if (adding.current) return;
    adding.current = true;
    setBusy(true);
    setFailure(null);
    try {
      await addEntry({ ...meal, servings: whole(servings.current) });
      await noteChange('list');
      setAsking(false);
      setAdded(true);
    } catch (err) {
      setFailure(err);
    }
    adding.current = false;
    setBusy(false);
  };

  if (!asking) {
    return (
      <>
        <Button id={`${id}-list`} kind="quiet" label={t('list.put_on')} onTap={ask} />
        {added && (
          <text id={`${id}-listed`} className="notice notice--done">
            {t('list.added')}
          </text>
        )}
      </>
    );
  }

  const refused =
    failure === null
      ? undefined
      : fieldMessage(failure, 'servings') === undefined
        ? (fieldMessage(failure, 'recipe_id') ??
          fieldMessage(failure, 'plat_id') ??
          errorMessage(failure))
        : undefined;

  return (
    <view id={`${id}-list-card`} className="card to-list">
      <TextField
        key={servingsTurn}
        id={`${id}-list-servings`}
        label={t('settings.servings')}
        type="number"
        value={servings.current}
        onChange={(value) => (servings.current = value)}
        maxlength={4}
        error={fieldMessage(failure, 'servings')}
      />
      {refused !== undefined && (
        <text id={`${id}-list-error`} className="notice notice--error">
          {refused}
        </text>
      )}
      <Button
        id={`${id}-list-confirm`}
        label={t('list.put_on')}
        onTap={() => void add()}
        disabled={busy}
      />
      <Button
        id={`${id}-list-cancel`}
        kind="quiet"
        label={t('common.cancel')}
        onTap={() => setAsking(false)}
        disabled={busy}
      />
    </view>
  );
}
