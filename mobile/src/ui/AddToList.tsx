import { useRef, useState } from '@lynx-js/react';

import { errorMessage, fieldMessage } from '../lib/api/client.js';
import type { EntryBody } from '../lib/api/list.js';
import type { Plat } from '../lib/api/plats.js';
import type { RecipeSummary } from '../lib/api/recipes.js';
import { t } from '../lib/i18n/index.js';
import { whole } from '../lib/recipe-form.js';
import { readSettings, say } from '../lib/writes.js';
import { Button } from './Button.js';
import { TextField } from './TextField.js';
import './AddToList.css';

export interface AddToListProps {
  /** Names its parts for the tests: `recipe` gives `recipe-list`. */
  id: string;
  /** The recipe or the dish the screen shows. */
  meal: Pick<EntryBody, 'recipe_id' | 'plat_id'>;
  /** What the list shows of it until the api was told, without a connection. */
  shown?: { recipe?: RecipeSummary; plat?: Plat };
}

/**
 * What puts the recipe or the dish a screen shows on the list of the user,
 * after the meals it holds: a button, which asks for how many people it is
 * cooked, as many as their settings say until another number is typed, then
 * hands it to the api. What the api refuses is said under what was typed.
 * Without a connection the meal is kept to be sent later (`lib/writes.ts`),
 * and the screen says so.
 *
 * The list is another bundle: a mark tells it to read again.
 */
export function AddToList({ id, meal, shown }: AddToListProps) {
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
  // How it went: `waiting` when the api is told later.
  const [added, setAdded] = useState<'sent' | 'waiting' | null>(null);
  const [failure, setFailure] = useState<unknown>(null);

  const ask = () => {
    servings.current = '';
    setAdded(null);
    setFailure(null);
    setAsking(true);
    // Left blank when the settings cannot be read: the api goes by them.
    void readSettings().then(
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
      const body = { ...meal, servings: whole(servings.current) };
      const how = await say({ kind: 'list.add', body, ...shown });
      setAsking(false);
      setAdded(how);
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
        {added !== null && (
          <text id={`${id}-listed`} className="notice notice--done">
            {t(added === 'waiting' ? 'writes.kept' : 'list.added')}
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
