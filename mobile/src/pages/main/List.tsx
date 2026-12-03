import { useEffect, useRef, useState } from '@lynx-js/react';

import { NetworkError, errorMessage, fieldMessage } from '../../lib/api/client.js';
import { type Entry, type List as Kept, generateList, getList } from '../../lib/api/list.js';
import { onOfflineChange } from '../../lib/api/reachability.js';
import { imageUrl } from '../../lib/api/recipes.js';
import { lastChange } from '../../lib/changes.js';
import { type MessageKey, t } from '../../lib/i18n/index.js';
import { STALE_MS, useFront } from '../../lib/lifecycle.js';
import { keepListed } from '../../lib/listed.js';
import { push } from '../../lib/nav.js';
import { keepRead, keptRead } from '../../lib/reads.js';
import { whole } from '../../lib/recipe-form.js';
import { madeOf, serves } from '../../lib/recipe-text.js';
import { isLocalEntry, overList, useWaiting } from '../../lib/waiting.js';
import { afterWrites, keptSettings, readSettings, say } from '../../lib/writes.js';
import { Button } from '../../ui/Button.js';
import { EmptyState } from '../../ui/EmptyState.js';
import { Loading } from '../../ui/Loading.js';
import { TextField } from '../../ui/TextField.js';
import { TabPage, type TabProps } from './tab.js';
import '../../ui/RecipeCard.css';
import { Tile } from '../../ui/Tile.js';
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
 * planned. It is generated, drawn by the api as the settings say in place
 * of what it held, or filled by hand: a meal is added and replaced on a
 * screen of its own, pushed on top (`meal-pick`), and taken off from here.
 *
 * Generating is asked twice: the first tap says what is replaced, and asks
 * how many meals and for how many people, for this once, as the settings
 * say until another number is typed. No list is replaced by one tap.
 *
 * A meal is a recipe or a dish, cooked for so many people, shown as it now
 * stands and opened on its own screen. It is cooked from here too, a step
 * at a time on a screen of its own (`cook`): a dish asks first which of
 * its recipes. One command is sent at a time, and
 * what the api says of it is said under what was tapped.
 *
 * The list is kept on the device as the api last said it (`lib/reads.ts`),
 * and so are the recipes of its meals (`lib/listed.ts`): it is shown at
 * once, then as the api says it, and it is read and cooked from when the
 * api cannot be reached. A meal taken off, put on or replaced without a
 * connection is shown so at once, and the api told later (`lib/writes.ts`);
 * generating takes the api.
 */
export function List({ active = true, above }: TabProps) {
  // The meals as the api last said them: `null` until it or the device did.
  const [said, setSaid] = useState<Entry[] | null>(null);
  const [unread, setUnread] = useState<unknown>(null);
  // What the api was not told yet is said over them.
  const waiting = useWaiting();
  // For how many a meal is cooked when nobody said: as the settings say.
  const [usual, setUsual] = useState(0);
  const entries = said && overList({ entries: said }, waiting, usual);
  // What is being done: generating, or the entry being taken off.
  const [busy, setBusy] = useState<string | null>(null);
  // Told apart from `busy`, which only changes with the next render.
  const running = useRef(false);
  const [done, setDone] = useState<MessageKey | null>(null);
  // What the api refused: of generating, or of the entry `id`.
  const [failure, setFailure] = useState<{ id?: string; err: unknown } | null>(null);
  // Whether generating was asked for, and is to be confirmed.
  const [drawing, setDrawing] = useState(false);
  // How many meals and for how many: the fields keep their own text.
  const meals = useRef('');
  const servings = useRef('');
  // The fields start again once the settings said how many.
  const [fieldsTurn, setFieldsTurn] = useState(0);
  // The entry of the dish that is asked which of its recipes to cook.
  const [choosing, setChoosing] = useState<string | null>(null);
  // Only the last thing asked is shown: an answer that comes late is dropped.
  const turn = useRef(0);
  // The marks the other screens left when the list was last read.
  const seen = useRef('');
  // When the api last said the list.
  const readAt = useRef(0);

  /** The list as the api says it, kept for the next time, and its recipes. */
  const hold = async (list: Kept) => {
    // Something that answers in the place of the api says no list.
    if (!Array.isArray(list?.entries)) return;
    await keepRead('list', list);
    readAt.current = Date.now();
    setSaid(list.entries);
    setUnread(null);
    void keepListed(list.entries);
  };

  /** The list as the device keeps it: what was just sent is said in it. */
  const showKept = async () => {
    const list = await keptRead<Kept>('list');
    if (Array.isArray(list?.entries)) setSaid(list.entries);
  };

  // How many times the list is being read.
  const asking = useRef(0);

  const load = () => {
    const asked = ++turn.current;
    asking.current++;
    afterWrites(getList).then(
      (list) => {
        asking.current--;
        if (asked === turn.current) void hold(list);
      },
      (err: unknown) => {
        asking.current--;
        if (asked !== turn.current) return;
        setUnread(err);
      }
    );
  };

  // Whether the api did not answer the last time the list was asked for.
  const missed = useRef(false);
  missed.current = unread !== null;

  useEffect(() => {
    void marks().then((mark) => (seen.current = mark));
    void keptSettings().then((settings) => setUsual(settings?.list.servings ?? 0));
    load();
    // The api answers again: it is asked what it could not say.
    return onOfflineChange((offline) => {
      // Unless it is the answer to what is being asked that says so.
      if (!offline && missed.current && asking.current === 0) load();
    });
  }, []);

  // What the device keeps is shown at once, until the api answers; and
  // again each time something that waited was sent.
  useEffect(() => {
    void showKept();
  }, [waiting]);

  // In front again: read again when another screen picked a meal, or wrote
  // one of the dishes or of the recipes, and when it was read long ago. The
  // list reads as the last command left it: at once, and once.
  useFront(active, () => {
    void marks().then((mark) => {
      if (mark !== seen.current) {
        seen.current = mark;
        setDone(null);
        setFailure(null);
        load();
      } else if (Date.now() - readAt.current > STALE_MS) {
        load();
      }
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

  /** Asks how the list is generated, and to confirm it. */
  const draw = () => {
    if (running.current) return;
    meals.current = '';
    servings.current = '';
    setDone(null);
    setFailure(null);
    setDrawing(true);
    // Left blank when the settings cannot be read: the api goes by them.
    void readSettings().then(
      (settings) => {
        if (meals.current !== '' || servings.current !== '') return;
        meals.current = String(settings.list.meals);
        servings.current = String(settings.list.servings);
        setFieldsTurn((turn) => turn + 1);
      },
      () => {}
    );
  };

  const generate = () =>
    send('generate', undefined, async () => {
      const list = await generateList({
        meals: whole(meals.current),
        servings: whole(servings.current),
      });
      // What was asked before is of the list that was replaced.
      turn.current++;
      await hold(list);
      setDrawing(false);
      setDone('list.generated');
    });

  const remove = (entry: Entry) =>
    send(entry.id, entry.id, async () => {
      const how = await say({ kind: 'list.remove', entry: entry.id });
      turn.current++;
      await showKept();
      setDone(how === 'waiting' && !isLocalEntry(entry.id) ? 'writes.kept' : 'list.removed');
    });

  const replace = (entry: Entry, title: string) => {
    if (running.current) return;
    void push('meal-pick', { entry: entry.id, servings: String(entry.servings), title });
  };

  const cook = (entry: Entry) => {
    if (running.current) return;
    const recipes = entry.plat ? entry.plat.recipes : entry.recipe ? [entry.recipe] : [];
    // A dish of several recipes is cooked one recipe at a time.
    if (entry.plat && recipes.length !== 1) {
      setChoosing((now) => (now === entry.id ? null : entry.id));
    } else if (recipes[0]) {
      void push('cook', { id: recipes[0].id, servings: String(entry.servings) });
    }
  };

  const add = () => {
    if (running.current) return;
    void push('meal-pick');
  };

  const count = entries?.length ?? 0;
  // Without a connection, the list as it was last read is enough.
  const offline = unread instanceof NetworkError && entries !== null;

  return (
    <TabPage id="list-scroll" above={above}>
      {drawing ? (
        <view id="list-generate-card" className="card list__generate">
          <text className="body">{t('list.generate.hint')}</text>
          <TextField
            key={`meals-${fieldsTurn}`}
            id="list-generate-meals"
            label={t('settings.meals')}
            type="number"
            value={meals.current}
            onChange={(value) => (meals.current = value)}
            maxlength={2}
            error={fieldMessage(failure?.err, 'meals')}
          />
          <TextField
            key={`servings-${fieldsTurn}`}
            id="list-generate-servings"
            label={t('settings.servings')}
            type="number"
            value={servings.current}
            onChange={(value) => (servings.current = value)}
            maxlength={4}
            error={fieldMessage(failure?.err, 'servings')}
          />
          <text className="muted">{t('list.generate.once')}</text>
          {count > 0 && (
            <text id="list-generate-replaces" className="body">
              {t(count === 1 ? 'list.generate.replaces.one' : 'list.generate.replaces', { count })}
            </text>
          )}
          {failure !== null && failure.id === undefined && (
            <text id="list-error" className="notice notice--error">
              {errorMessage(failure.err)}
            </text>
          )}
          <Button
            id="list-generate-confirm"
            label={t(
              busy === 'generate'
                ? 'list.generating'
                : count > 0
                  ? 'list.generate.confirm'
                  : 'list.generate'
            )}
            onTap={() => void generate()}
            disabled={busy !== null}
          />
          <Button
            id="list-generate-cancel"
            kind="quiet"
            label={t('common.cancel')}
            onTap={() => {
              setDrawing(false);
              setFailure(null);
            }}
            disabled={busy !== null}
          />
        </view>
      ) : (
        <>
          <Button
            id="list-generate"
            label={t('list.generate')}
            onTap={draw}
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
        </>
      )}
      {done !== null && (
        <text id="list-done" className="notice notice--done">
          {t(done)}
        </text>
      )}
      {offline && (
        <text id="list-offline" className="notice notice--quiet">
          {t('offline.kept')}
        </text>
      )}
      {unread !== null && !offline && (
        <view className="failure">
          <text id="list-unread" className="notice notice--error">
            {errorMessage(unread)}
          </text>
          <Button id="list-retry" kind="quiet" label={t('common.retry')} onTap={load} />
        </view>
      )}
      {entries === null && unread === null && <Loading id="list-loading" kind="cards" />}
      {entries !== null && count === 0 && (unread === null || offline) && (
        <EmptyState id="list-none" title={t('list.empty.title')} text={t('list.empty')} />
      )}
      {count > 0 && (
        <text id="list-count" className="label">
          {t(count === 1 ? 'list.meals.one' : 'list.meals', { count })}
        </text>
      )}
      {entries?.map((entry) => {
        const meal = shown(entry);
        const off = busy !== null;
        const action = off ? 'meal__action meal__action--off' : 'meal__action';
        // A meal the api does not hold yet has nothing to be replaced in.
        const fixed = off || isLocalEntry(entry.id);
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
              <view className="meal__picture">
                {meal.image ? (
                  <image
                    className="meal__image"
                    src={imageUrl(meal.image.small)}
                    mode="aspectFill"
                  />
                ) : (
                  <Tile id={entry.id} />
                )}
              </view>
              <view className="rcard__body">
                <text className="pcard__title" text-maxline="2">
                  {meal.title}
                </text>
                {meal.madeOf !== '' && (
                  <text className="rcard__meta meal__made-of" text-maxline="2">
                    {meal.madeOf}
                  </text>
                )}
                {entry.servings > 0 && (
                  <text className="rcard__meta meal__serves">{serves(entry.servings)}</text>
                )}
                {entry.waiting && (
                  <text id={`meal-${entry.id}-waiting`} className="small">
                    {t('writes.entry')}
                  </text>
                )}
              </view>
              <text className="muted">›</text>
            </view>
            <view className="meal__actions">
              <text
                id={`meal-${entry.id}-cook`}
                className={`${action} meal__action--cook`}
                accessibility-element={true}
                accessibility-label={t('cook.start_of', { title: meal.title })}
                accessibility-traits="button"
                bindtap={off ? undefined : () => cook(entry)}
              >
                {t('cook.start')}
              </text>
              <text
                id={`meal-${entry.id}-replace`}
                className={`${fixed ? 'meal__action meal__action--off' : action} meal__action--divided`}
                accessibility-element={true}
                accessibility-label={t('list.replace_of', { title: meal.title })}
                accessibility-traits="button"
                bindtap={fixed ? undefined : () => replace(entry, meal.title)}
              >
                {t('list.replace')}
              </text>
              <view className="meal__gap" />
              <text
                id={`meal-${entry.id}-remove`}
                className={`${action} meal__action--divided meal__action--remove`}
                accessibility-element={true}
                accessibility-label={t('list.remove_of', { title: meal.title })}
                accessibility-traits="button"
                bindtap={off ? undefined : () => void remove(entry)}
              >
                {t('list.remove')}
              </text>
            </view>
            {choosing === entry.id && entry.plat && (
              <view id={`meal-${entry.id}-recipes`} className="meal__cook">
                <text className="muted meal__cook-hint">
                  {t(entry.plat.recipes.length === 0 ? 'dish.no_recipe' : 'cook.which')}
                </text>
                {entry.plat.recipes.map((recipe) => (
                  <view
                    key={recipe.id}
                    id={`meal-${entry.id}-cook-${recipe.id}`}
                    className="row"
                    accessibility-element={true}
                    accessibility-label={t('cook.start_of', { title: recipe.title })}
                    accessibility-traits="button"
                    bindtap={() =>
                      void push('cook', { id: recipe.id, servings: String(entry.servings) })
                    }
                  >
                    <text className="body">{recipe.title}</text>
                    <text className="muted">›</text>
                  </view>
                ))}
              </view>
            )}
            {failure?.id === entry.id && (
              <text id={`meal-${entry.id}-error`} className="notice notice--error meal__refusal">
                {errorMessage(failure.err)}
              </text>
            )}
          </view>
        );
      })}
    </TabPage>
  );
}
