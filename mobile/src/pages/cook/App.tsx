import { useEffect, useRef, useState } from '@lynx-js/react';

import { ApiError, errorMessage } from '../../lib/api/client.js';
import { type Recipe, getRecipe } from '../../lib/api/recipes.js';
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
import { formatClock, remainingSeconds } from '../../lib/countdown.js';
import { insets } from '../../lib/device.js';
import { t } from '../../lib/i18n/index.js';
import { setKeepAwake } from '../../lib/keep-awake.js';
import { useShown } from '../../lib/lifecycle.js';
import { back, pageParams } from '../../lib/nav.js';
import { ingredientAmount } from '../../lib/recipe-text.js';
import { cancelTimerAlarm, scheduleTimerAlarm } from '../../lib/timer-alarm.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { Loading } from '../../ui/Loading.js';
import { Meter } from '../../ui/Meter.js';
import { Screen } from '../../ui/Screen.js';
import { Uses, usedBy } from '../../ui/Uses.js';
import './App.css';

/** How often the countdown of a running timer is shown anew. */
const TICK_MS = 500;

/**
 * A recipe being cooked, the phone on the counter: `cook.lynx.bundle`,
 * opened with the `id` of the recipe. One step at a time, in a text read
 * from across the counter, with how much it takes of what it names, every
 * ingredient under it, and the screen kept on for as long as it is shown.
 *
 * A step that has something to wait for has a timer the user starts. The
 * system rings it (`lib/timer-alarm.ts`), the app in front or not; this
 * screen only shows what is left, counted from the time it rings at.
 *
 * The step the user is on and the timers they started are kept on the
 * device (`lib/cooking.ts`), and so is the recipe as it was last read:
 * closing the screen or the app leaves them, to come back to, and no
 * connection is needed. Finishing the last step, or stopping, forgets them.
 * The api is asked for the recipe, never told anything.
 */
export function App() {
  const id = pageParams().id ?? '';
  // `undefined` until the device or the api had it.
  const [recipe, setRecipe] = useState<Recipe | undefined>(undefined);
  // `undefined` until the device said where the user left it.
  const [cooking, setCooking] = useState<Cooking | undefined>(undefined);
  const [failure, setFailure] = useState<unknown>(null);
  const [now, setNow] = useState(() => Date.now());
  const turn = useRef(0);
  // Finished, stopped, or of a recipe that is gone: nothing is kept anymore.
  const over = useRef(false);

  const ring = (step: number, at: number, title: string) =>
    scheduleTimerAlarm({
      id: timerId(id, step),
      at,
      title,
      body: t('cook.timer.notify', { number: step + 1 }),
    });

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
      setCooking(left ?? { step: 0, timers: {}, title: '', steps: 0 });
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

  // While a timer runs, what is left of it is counted again and again.
  const timers = cooking?.timers;
  useEffect(() => {
    const running = () => Object.values(timers ?? {}).some((rings) => rings > Date.now());
    if (!running()) return;
    const handle = setInterval(() => {
      setNow(Date.now());
      if (!running()) clearInterval(handle);
    }, TICK_MS);
    return () => clearInterval(handle);
  }, [timers]);

  // Back in front: the countdown stood still while the app was away.
  useShown(() => setNow(Date.now()));

  const go = (step: number) => {
    if (cooking) setCooking({ ...cooking, step });
  };

  const start = (step: number, minutes: number) => {
    if (!cooking || !recipe) return;
    const rings = Date.now() + minutes * 60_000;
    setNow(Date.now());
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
  const rings = timers?.[String(at)];
  const left = rings === undefined ? 0 : remainingSeconds(rings, now);
  // The timers of the other steps, still running or rung.
  const others = Object.entries(timers ?? {})
    .map(([step, when]) => ({ step: Number(step), left: remainingSeconds(when, now) }))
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
                      <text
                        key={timer.step}
                        id={`cook-timer-${timer.step}`}
                        className={timer.left > 0 ? 'cook__other' : 'cook__other cook__other--rung'}
                        accessibility-element={true}
                        accessibility-traits="button"
                        bindtap={() => go(timer.step)}
                      >
                        {t('cook.timer.other', {
                          number: timer.step + 1,
                          time: timer.left > 0 ? formatClock(timer.left) : t('cook.timer.rung'),
                        })}
                      </text>
                    ))}
                    <text id="cook-step" className="cook__text">
                      {current.text}
                    </text>
                    <Uses
                      id="cook-uses"
                      large={true}
                      ingredients={usedBy(current, recipe.ingredients)}
                    />
                    {rings !== undefined ? (
                      <view id="cook-timer" className="card cook__timer">
                        {left > 0 ? (
                          <>
                            <text className="muted cook__timer-label">
                              {t('cook.timer.running')}
                            </text>
                            <text id="cook-timer-clock" className="cook__clock">
                              {formatClock(left)}
                            </text>
                            <Button
                              id="cook-timer-stop"
                              kind="quiet"
                              label={t('cook.timer.stop')}
                              onTap={() => drop(at)}
                            />
                          </>
                        ) : (
                          <>
                            <text id="cook-timer-rung" className="cook__clock cook__clock--rung">
                              {t('cook.timer.rung')}
                            </text>
                            <Button
                              id="cook-timer-dismiss"
                              kind="quiet"
                              label={t('cook.timer.dismiss')}
                              onTap={() => drop(at)}
                            />
                          </>
                        )}
                      </view>
                    ) : (
                      current.timer_minutes !== undefined && (
                        <Button
                          id="cook-timer-start"
                          kind="quiet"
                          label={t('cook.timer.start', { minutes: current.timer_minutes })}
                          onTap={() => start(at, current.timer_minutes!)}
                        />
                      )
                    )}
                  </>
                )}

                {recipe.ingredients.length > 0 && (
                  <>
                    <text className="h2">{t('recipe.ingredients')}</text>
                    <view id="cook-ingredients" className="cook__ingredients">
                      {recipe.ingredients.map((ingredient, index) => (
                        <view key={index} className="cook__ingredient">
                          <text className="cook__amount">{ingredientAmount(ingredient)}</text>
                          <text className="cook__name">{ingredient.name}</text>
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
