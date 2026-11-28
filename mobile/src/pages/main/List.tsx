import { useEffect, useRef, useState } from '@lynx-js/react';

import { errorMessage } from '../../lib/api/client.js';
import { type Entry, generateList, getList, removeEntry } from '../../lib/api/list.js';
import { imageUrl } from '../../lib/api/recipes.js';
import { lastChange } from '../../lib/changes.js';
import { type MessageKey, t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { push } from '../../lib/nav.js';
import { madeOf, serves } from '../../lib/recipe-text.js';
import { Button } from '../../ui/Button.js';
import '../../ui/RecipeCard.css';
import './List.css';

/**
 * The marks the other screens left about what the list shows: its meals,
 * and the dishes and the recipes they are.
 */
async function marks(): Promise<string> {
  const [list, plats, recipes] = await Promise.all([
    lastChange('list'),
    lastChange('plats'),
    lastChange('recipes'),
  ]);
  return `${list}/${plats}/${recipes}`;
}

/** What an entry shows of its meal, a recipe or a dish. */
function shown(entry: Entry) {
  if (entry.plat) {
    const plat = entry.plat;
    return {
      title: plat.name,
      madeOf: madeOf(plat),
      image: plat.recipes.find((recipe) => recipe.image)?.image,
      open: () => void push('dish', { id: plat.id }),
    };
  }
  const recipe = entry.recipe;
  return {
    title: recipe?.title ?? '',
    madeOf: '',
    image: recipe?.image,
    open: () => {
      if (recipe) void push('recipe', { id: recipe.id });
    },
  };
}

/**
 * The list of the user: the meals they plan to cook, in the order they were
 * planned. It is generated in one action, drawn by the api as the settings
 * say in place of what it held, or filled by hand: a meal is added and
 * replaced on a screen of its own, pushed on top (`meal-pick`), and taken
 * off from here.
 *
 * A meal is a recipe or a dish, cooked for so many people, shown as it now
 * stands and opened on its own screen. One command is sent at a time, and
 * what the api says of it is said under what was tapped.
 */
export function List() {
  // `null` until the api answered.
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [unread, setUnread] = useState<unknown>(null);
  // What is being done: generating, or the entry being taken off.
  const [busy, setBusy] = useState<string | null>(null);
  // Told apart from `busy`, which only changes with the next render.
  const running = useRef(false);
  const [done, setDone] = useState<MessageKey | null>(null);
  // What the api refused: of generating, or of the entry `id`.
  const [failure, setFailure] = useState<{ id?: string; err: unknown } | null>(null);
  // Only the last thing asked is shown: an answer that comes late is dropped.
  const turn = useRef(0);
  // The marks the other screens left when the list was last read.
  const seen = useRef('');

  const load = () => {
    const asked = ++turn.current;
    getList().then(
      (list) => {
        if (asked !== turn.current) return;
        setEntries(list.entries);
        setUnread(null);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        setUnread(err);
      }
    );
  };

  useEffect(() => {
    void marks().then((mark) => (seen.current = mark));
    load();
  }, []);

  // Back in front: read again when a screen pushed on top picked a meal, or
  // wrote one of the dishes or of the recipes. The list reads as the last
  // command left it: once is enough.
  useShown(() => {
    void marks().then((mark) => {
      if (mark === seen.current) return;
      seen.current = mark;
      setDone(null);
      setFailure(null);
      load();
    });
  });

  /** Sends `command`, one at a time, and says how it went. */
  const send = async (what: string, id: string | undefined, command: () => Promise<void>) => {
    if (running.current) return;
    running.current = true;
    setBusy(what);
    setDone(null);
    setFailure(null);
    try {
      await command();
    } catch (err) {
      setFailure({ id, err });
    }
    running.current = false;
    setBusy(null);
  };

  const generate = () =>
    send('generate', undefined, async () => {
      const list = await generateList();
      // What was asked before is of the list that was replaced.
      turn.current++;
      setEntries(list.entries);
      setUnread(null);
      setDone('list.generated');
    });

  const remove = (entry: Entry) =>
    send(entry.id, entry.id, async () => {
      await removeEntry(entry.id);
      turn.current++;
      setEntries((now) => now?.filter((one) => one.id !== entry.id) ?? null);
      setDone('list.removed');
    });

  const replace = (entry: Entry, title: string) => {
    if (running.current) return;
    void push('meal-pick', { entry: entry.id, servings: String(entry.servings), title });
  };

  const add = () => {
    if (running.current) return;
    void push('meal-pick');
  };

  const count = entries?.length ?? 0;

  return (
    <>
      <Button
        id="list-generate"
        label={t(busy === 'generate' ? 'list.generating' : 'list.generate')}
        onTap={() => void generate()}
        disabled={busy !== null}
      />
      <Button
        id="list-add"
        kind="quiet"
        label={t('list.add')}
        onTap={add}
        disabled={busy !== null}
      />
      <text className="muted">{t('list.generate.hint')}</text>
      {failure !== null && failure.id === undefined && (
        <text id="list-error" className="notice notice--error">
          {errorMessage(failure.err)}
        </text>
      )}
      {done !== null && (
        <text id="list-done" className="notice notice--done">
          {t(done)}
        </text>
      )}
      {unread !== null && (
        <view className="list__failure">
          <text id="list-unread" className="notice notice--error">
            {errorMessage(unread)}
          </text>
          <Button id="list-retry" kind="quiet" label={t('common.retry')} onTap={load} />
        </view>
      )}
      {entries !== null && count === 0 && unread === null && (
        <text id="list-none" className="muted">
          {t('list.empty')}
        </text>
      )}
      {count > 0 && (
        <text id="list-count" className="muted">
          {t(count === 1 ? 'list.meals.one' : 'list.meals', { count })}
        </text>
      )}
      {entries?.map((entry) => {
        const meal = shown(entry);
        const off = busy !== null;
        const action = off ? 'meal__action meal__action--off' : 'meal__action';
        return (
          <view key={entry.id} id={`meal-${entry.id}`} className="card">
            <view
              id={`meal-${entry.id}-open`}
              className="meal__head"
              accessibility-element={true}
              accessibility-label={meal.title}
              accessibility-traits="button"
              bindtap={meal.open}
            >
              <view className="rcard__picture">
                {meal.image && (
                  <image
                    className="rcard__image"
                    src={imageUrl(meal.image.small)}
                    mode="aspectFill"
                  />
                )}
              </view>
              <view className="rcard__body">
                <text className="rcard__title" text-maxline="2">
                  {meal.title}
                </text>
                {meal.madeOf !== '' && (
                  <text className="rcard__meta meal__made-of" text-maxline="2">
                    {meal.madeOf}
                  </text>
                )}
                <text className="rcard__meta meal__serves">{serves(entry.servings)}</text>
              </view>
              <text className="muted">›</text>
            </view>
            <view className="meal__actions">
              <text
                id={`meal-${entry.id}-replace`}
                className={action}
                accessibility-element={true}
                accessibility-label={t('list.replace_of', { title: meal.title })}
                accessibility-traits="button"
                bindtap={off ? undefined : () => replace(entry, meal.title)}
              >
                {t('list.replace')}
              </text>
              <text
                id={`meal-${entry.id}-remove`}
                className={`${action} meal__action--remove`}
                accessibility-element={true}
                accessibility-label={t('list.remove_of', { title: meal.title })}
                accessibility-traits="button"
                bindtap={off ? undefined : () => void remove(entry)}
              >
                {t('list.remove')}
              </text>
            </view>
            {failure?.id === entry.id && (
              <text id={`meal-${entry.id}-error`} className="notice notice--error meal__refusal">
                {errorMessage(failure.err)}
              </text>
            )}
          </view>
        );
      })}
    </>
  );
}
