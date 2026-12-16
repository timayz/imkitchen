import { useEffect, useRef, useState } from '@lynx-js/react';

import { ApiError, errorMessage } from '../../lib/api/client.js';
import { type Recipe, getRecipe, imageUrl } from '../../lib/api/recipes.js';
import {
  type Cooking,
  cookingOf,
  endCooking,
  forgetRecipe,
  keepRecipe,
  keptRecipe,
  saveCooking,
  timerId,
} from '../../lib/cooking.js';
import { insets } from '../../lib/device.js';
import { t } from '../../lib/i18n/index.js';
import { setKeepAwake } from '../../lib/keep-awake.js';
import { useShown } from '../../lib/lifecycle.js';
import { back, pageParams } from '../../lib/nav.js';
import { feeds, ingredientAmount, serves, servingsOf, takenFor } from '../../lib/recipe-text.js';
import { allowTimerAlarms, cancelTimerAlarm, scheduleTimerAlarm } from '../../lib/timer-alarm.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { Loading } from '../../ui/Loading.js';
import { Meter } from '../../ui/Meter.js';
import { Screen } from '../../ui/Screen.js';
import { Uses, usedBy } from '../../ui/Uses.js';
import { OtherTimer, Timer } from './Timer.js';
import './App.css';

/**
 * A recipe being cooked, the phone on the counter: `cook.lynx.bundle`,
 * opened with the `id` of the recipe, and with the `servings` of the meal
 * when it is one of the list: the recipe is made whole times, as many as
 * feeds them (`feeds`), as the groceries were bought, and once, as it is
 * written, otherwise. One step at a time, in a text read
 * from across the counter, with how much it takes of what it names, every
 * ingredient under it, and the screen kept on for as long as it is shown.
 *
 * A step that has something to wait for has a timer the user starts. The
 * system rings it (`lib/timer-alarm.ts`), the app in front or not; this
 * screen only shows what is left, counted from the time it rings at by
 * what shows it (`Timer.tsx`): the screen itself is not drawn again as the
 * seconds go by. Where the system only rings on time for an app the person
 * allowed to (Android 14 and later), a running timer says that it may ring
 * late, with the way to the setting; back from it, the rings are set again.
 *
 * The step the user is on and the timers they started are kept on the
 * device (`lib/cooking.ts`), and so is the recipe as it was last read:
 * closing the screen or the app leaves them, to come back to, and no
 * connection is needed. Finishing the last step, or stopping, forgets them.
 * The api is asked for the recipe, never told anything.
 */
export function App() {
  const params = pageParams();
  const id = params.id ?? '';
  // For how many the meal of the list is, when it was opened from one.
  const listed = servingsOf(params.servings);
  // `undefined` until the device or the api had it.
  const [recipe, setRecipe] = useState<Recipe | undefined>(undefined);
  // `undefined` until the device said where the user left it.
  const [cooking, setCooking] = useState<Cooking | undefined>(undefined);
  const [failure, setFailure] = useState<unknown>(null);
  const turn = useRef(0);
  // Finished, stopped, or of a recipe that is gone: nothing is kept anymore.
  const over = useRef(false);
  // The system does not hold itself to the time of the rings: they may be late.
  const [late, setLate] = useState(false);

  const ring = (step: number, at: number, title: string) =>
    scheduleTimerAlarm(
      {
        id: timerId(id, step),
        at,
        title,
        body: t('cook.timer.notify', { number: step + 1 }),
      },
      setLate
    );

  const load = () => {
    const asked = ++turn.current;
    getRecipe(id).then(
      (read) => {
        if (asked !== turn.current || over.current) return;
        setRecipe(read);
        setFailure(null);
        void keepRecipe(read);
      },
      (err: unknown) => {
        if (asked !== turn.current) return;
        // Deleted from another device: there is nothing left to cook.
        if (err instanceof ApiError && err.status === 404) {
          over.current = true;
          void forgetRecipe(id);
        }
        setFailure(err);
      }
    );
  };

  useEffect(() => {
    setKeepAwake(true);
    void Promise.all([keptRecipe(id), cookingOf(id)]).then(([read, left]) => {
      // Unless the api was faster than the device.
      setRecipe((had) => had ?? read ?? undefined);
      // A cooking that is come back to stays for as many as it was started for.
      setCooking({
        ...(left ?? { step: 0, timers: {}, title: '', steps: 0 }),
        servings: listed ?? left?.servings,
      });
      // The system forgets its alarms when the phone restarts: set again.
      Object.entries(left?.timers ?? {}).forEach(([step, at]) => {
        if (at > Date.now()) ring(Number(step), at, left!.title);
      });
    });
    load();
    return () => setKeepAwake(false);
  }, []);

  const steps = recipe?.instructions ?? [];
  const count = steps.length;
  // The recipe may have lost steps since the user left it.
  const at = Math.min(Math.max(cooking?.step ?? 0, 0), Math.max(count - 1, 0));

  useEffect(() => {
    if (!recipe || !cooking || count === 0 || over.current) return;
    void saveCooking(id, { ...cooking, step: at, title: recipe.title, steps: count });
  }, [recipe, cooking]);

  const timers = cooking?.timers;

  // Back in front, maybe from the settings where the rings were allowed to
  // be on time: those still to come are set again, as the system now lets.
  useShown(() => {
    if (!late || !cooking) return;
    Object.entries(cooking.timers).forEach(([step, at]) => {
      if (at > Date.now()) ring(Number(step), at, recipe?.title ?? cooking.title);
    });
  });

  const go = (step: number) => {
    if (cooking) setCooking({ ...cooking, step });
  };

  const start = (step: number, minutes: number) => {
    if (!cooking || !recipe) return;
    const rings = Date.now() + minutes * 60_000;
    setCooking({ ...cooking, timers: { ...cooking.timers, [step]: rings } });
    ring(step, rings, recipe.title);
  };

  /** Stops the timer of `step`, running or ringing. */
  const drop = (step: number) => {
    if (!cooking) return;
    const left = { ...cooking.timers };
    delete left[String(step)];
    setCooking({ ...cooking, timers: left });
    cancelTimerAlarm(timerId(id, step));
  };

  /** The cooking is finished, or stopped: nothing of it is kept. */
  const end = () => {
    if (over.current) return;
    over.current = true;
    void endCooking(id).then(back);
  };

  const gone = failure instanceof ApiError && failure.status === 404;
  const shown = recipe !== undefined && cooking !== undefined && !gone;
  const current = steps[at];
  // Whole recipes, as the groceries were bought: one for 2 is made twice for 3.
  const asked = cooking?.servings;
  const servings =
    recipe && asked !== undefined
      ? feeds(recipe.servings, asked)
      : (asked ?? recipe?.servings ?? 0);
  const ingredients = recipe ? takenFor(recipe.ingredients, recipe.servings, servings) : [];
  const rings = timers?.[String(at)];
  // The timers of the other steps, still running or rung.
  const others = Object.entries(timers ?? {})
    .map(([step, when]) => ({ step: Number(step), rings: when }))
    .filter((timer) => timer.step !== at && timer.step < count)
    .sort((a, b) => a.step - b.step);

  return (
    <Screen>
      <view className="cook__body">
        <scroll-view className="page__scroll" scroll-orientation="vertical">
          <view className="content">
            <BackLink id="cook-back" />
            {/* Without a connection the recipe is cooked as it was last read. */}
            {failure !== null && (recipe === undefined || gone) && (
              <text id="cook-error" className="notice notice--error">
                {errorMessage(failure)}
              </text>
            )}
            {failure !== null && recipe === undefined && !gone && (
              <Button id="cook-retry" kind="quiet" label={t('common.retry')} onTap={load} />
            )}
            {failure === null && !shown && <Loading id="cook-loading" kind="page" />}
            {shown && (
              <>
                <text id="cook-title" className="cook__title">
                  {recipe.title}
                </text>
                <text id="cook-servings" className="small">
                  {serves(servings)}
                </text>
                {count > 1 && <Meter id="cook-marks" value={at + 1} max={count} marks={true} />}
                {current === undefined ? (
                  <text id="cook-no-step" className="body">
                    {t('cook.no_step')}
                  </text>
                ) : (
                  <>
                    <text id="cook-progress" className="label">
                      {t('cook.step_of', { number: at + 1, count })}
                    </text>
                    {others.map((timer) => (
                      <OtherTimer
                        key={timer.step}
                        step={timer.step}
                        rings={timer.rings}
                        onGo={() => go(timer.step)}
                      />
                    ))}
                    <text id="cook-step" className="cook__text">
                      {current.text}
                    </text>
                    {current.image && (
                      <image
                        id="cook-step-image"
                        className="cook__photo"
                        src={imageUrl(current.image.large)}
                        mode="aspectFill"
                      />
                    )}
                    <Uses id="cook-uses" large={true} ingredients={usedBy(current, ingredients)} />
                    {rings !== undefined ? (
                      <Timer
                        rings={rings}
                        late={late}
                        onAllow={allowTimerAlarms}
                        onDrop={() => drop(at)}
                      />
                    ) : (
                      current.timer_minutes !== undefined && (
                        <Button
                          id="cook-timer-start"
                          kind="sun"
                          label={t('cook.timer.start', { minutes: current.timer_minutes })}
                          onTap={() => start(at, current.timer_minutes!)}
                        />
                      )
                    )}
                  </>
                )}

                {ingredients.length > 0 && (
                  <>
                    <text className="h2">{t('recipe.ingredients')}</text>
                    <view id="cook-ingredients" className="cook__ingredients">
                      {ingredients.map((ingredient, index) => (
                        <view
                          key={index}
                          className={
                            index > 0
                              ? 'cook__ingredient cook__ingredient--divided'
                              : 'cook__ingredient'
                          }
                        >
                          <text className="cook__amount">{ingredientAmount(ingredient)}</text>
                          <view className="cook__named">
                            <text className="cook__name">{ingredient.name}</text>
                            {ingredient.note !== undefined && (
                              <text className="muted">{ingredient.note}</text>
                            )}
                          </view>
                        </view>
                      ))}
                    </view>
                  </>
                )}

                {current !== undefined && (
                  <text
                    id="cook-stop"
                    className="link cook__stop"
                    accessibility-element={true}
                    accessibility-traits="button"
                    bindtap={end}
                  >
                    {t('cook.stop')}
                  </text>
                )}
              </>
            )}
          </view>
        </scroll-view>
      </view>
      {shown && current !== undefined && (
        <view className="cook__footer">
          <view className="cook__side">
            <Button
              id="cook-previous"
              kind="quiet"
              large={true}
              label={t('cook.previous')}
              onTap={() => go(at - 1)}
              disabled={at === 0}
            />
          </view>
          <view className="cook__main">
            {at === count - 1 ? (
              <Button id="cook-finish" large={true} label={t('cook.finish')} onTap={end} />
            ) : (
              <Button id="cook-next" large={true} label={t('cook.next')} onTap={() => go(at + 1)} />
            )}
          </view>
        </view>
      )}
      {/* What sits behind the home indicator. */}
      <view style={{ height: `${insets().bottom}px` }} />
    </Screen>
  );
}
