import { useEffect, useRef, useState } from '@lynx-js/react';

import { errorMessage, onCommand } from '../../lib/api/client.js';
import type { Step } from '../../lib/api/tutorial.js';
import { type MessageKey, t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { type Bundle, push } from '../../lib/nav.js';
import {
  currentStep,
  followTutorial,
  forgetTutorial,
  refreshTutorial,
  skip,
  stepNumber,
  tutorialOver,
  tutorialShown,
  useTutorial,
  watchTutorial,
} from '../../lib/tutorial.js';
import { Button } from '../../ui/Button.js';
import { Meter } from '../../ui/Meter.js';
import type { TabKey } from './App.js';
import './Tutorial.css';

/** Where a step is done: a tab of the shell, or a screen pushed on top. */
interface Way {
  id: string;
  label: MessageKey;
  tab?: TabKey;
  bundle?: Bundle;
}

/** What a step asks of the user, and where it is done: the first way leads. */
const GUIDES: Record<Step, { title: MessageKey; text: MessageKey; ways: Way[] }> = {
  recipe: {
    title: 'tutorial.recipe',
    text: 'tutorial.recipe.text',
    ways: [
      { id: 'write', label: 'tutorial.recipe.write', bundle: 'recipe-edit' },
      { id: 'import', label: 'tutorial.recipe.import', bundle: 'recipe-import' },
    ],
  },
  plat: {
    title: 'tutorial.plat',
    text: 'tutorial.plat.text',
    ways: [{ id: 'compose', label: 'tutorial.plat.compose', bundle: 'dish-edit' }],
  },
  settings: {
    title: 'tutorial.settings',
    text: 'tutorial.settings.text',
    ways: [{ id: 'open', label: 'tutorial.settings.open', tab: 'settings' }],
  },
  list: {
    title: 'tutorial.list',
    text: 'tutorial.list.text',
    ways: [
      { id: 'open', label: 'tutorial.list.open', tab: 'list' },
      { id: 'pick', label: 'tutorial.list.pick', bundle: 'meal-pick' },
    ],
  },
  groceries: {
    title: 'tutorial.groceries',
    text: 'tutorial.groceries.text',
    ways: [{ id: 'open', label: 'tutorial.groceries.open', tab: 'groceries' }],
  },
};

/**
 * The tutorial, above every tab: the five steps a new user is walked
 * through, done with what they really do in the app. It shows the step the
 * user is at with where it is done, and every step when asked. Nothing once
 * it is skipped, and until the api said where the user is.
 *
 * It is the api's, so it is the same on every device, the web application
 * included: who leaves finds it where they left it. The shell keeps it as
 * the api says it (`useTutorialWatch`), and every tab shows it at its top.
 * It is skipped from here, and skipped or started over from the settings.
 */
export function Tutorial({
  tab,
  onTab,
  all = false,
  onAll,
}: {
  tab: TabKey;
  onTab: (tab: TabKey) => void;
  /** Every step, or only the one the user is at: the same on every tab. */
  all?: boolean;
  onAll?: (all: boolean) => void;
}) {
  const tutorial = useTutorial();
  const [busy, setBusy] = useState(false);
  // Told apart from `busy`, which only changes with the next render.
  const running = useRef(false);
  const [failure, setFailure] = useState<unknown>(null);

  if (tutorial === null || tutorial.skipped) return null;

  const leave = async () => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    setFailure(null);
    try {
      await skip();
    } catch (err) {
      setFailure(err);
    }
    running.current = false;
    setBusy(false);
  };

  const go = (way: Way) => {
    if (way.tab) onTab(way.tab);
    else if (way.bundle) void push(way.bundle);
  };

  const refused = failure !== null && (
    <text id="tutorial-error" className="notice notice--error tutorial__refusal">
      {errorMessage(failure)}
    </text>
  );

  const current = currentStep(tutorial);
  if (current === undefined) {
    return (
      <view id="tutorial" className="card tutorial">
        <text className="label">{t('tutorial.done.title')}</text>
        <text className="muted">{t('tutorial.done.text')}</text>
        <view className="tutorial__foot">
          <Link id="tutorial-skip" label={t('tutorial.close')} off={busy} onTap={leave} />
        </view>
        {refused}
      </view>
    );
  }

  const count = tutorial.steps.length;
  const shown = all ? tutorial.steps : tutorial.steps.filter(({ step }) => step === current);

  return (
    <view id="tutorial" className="card tutorial">
      <text id="tutorial-at" className="label">
        {`${t('tutorial.title')} · ${t('cook.step_of', { number: stepNumber(current), count })}`}
      </text>
      <Meter
        id="tutorial-meter"
        value={tutorial.steps.filter(({ completed }) => completed).length}
        max={count}
      />
      {all && <text className="muted">{t('tutorial.text')}</text>}
      {shown.map(({ step, completed }) => {
        const guide = GUIDES[step];
        const title = t(guide.title);
        const at = step === current;
        // The way to the tab that is shown leads nowhere.
        const ways = completed ? [] : guide.ways.filter((way) => way.tab !== tab);
        return (
          <view key={step} id={`tutorial-${step}`} className="tutorial__step">
            <view
              className={
                completed
                  ? 'tutorial__badge tutorial__badge--done'
                  : at
                    ? 'tutorial__badge tutorial__badge--at'
                    : 'tutorial__badge'
              }
            >
              <text
                className={
                  completed
                    ? 'tutorial__number tutorial__number--done'
                    : at
                      ? 'tutorial__number tutorial__number--at'
                      : 'tutorial__number'
                }
              >
                {completed ? '✓' : stepNumber(step)}
              </text>
            </view>
            <view className="tutorial__body">
              <text
                className={completed ? 'tutorial__title tutorial__title--done' : 'tutorial__title'}
                accessibility-element={true}
                accessibility-label={completed ? t('tutorial.step_done', { title }) : title}
              >
                {title}
              </text>
              {at && <text className="muted">{t(guide.text)}</text>}
              {at &&
                ways.map((way, index) => (
                  <Button
                    key={way.id}
                    id={`tutorial-${step}-${way.id}`}
                    kind={index === 0 ? 'primary' : 'quiet'}
                    label={t(way.label)}
                    onTap={() => go(way)}
                  />
                ))}
              {!at && ways.length > 0 && (
                <view className="tutorial__ways">
                  {ways.map((way) => (
                    <Link
                      key={way.id}
                      id={`tutorial-${step}-${way.id}`}
                      label={t(way.label)}
                      onTap={() => go(way)}
                    />
                  ))}
                </view>
              )}
            </view>
          </view>
        );
      })}
      <view className="tutorial__foot">
        <Link
          id="tutorial-steps"
          label={t(all ? 'tutorial.one_step' : 'tutorial.all_steps')}
          onTap={() => onAll?.(!all)}
        />
        <Link id="tutorial-skip" label={t('tutorial.skip')} off={busy} quiet={true} onTap={leave} />
      </view>
      {refused}
    </view>
  );
}

/**
 * Keeps the tutorial as the api says it, for the shell: read when the app
 * starts, and again each time it may have moved. A command of a tab went
 * through: a moment later, for the api to have noted the step. The tab
 * changes: another device may have moved it, unless it is over. The app or
 * the shell is back in front: once, and a moment later when a screen pushed
 * on top did what the step asks for (`tutorialShown`). It is forgotten with
 * the shell.
 */
export function useTutorialWatch(tab: TabKey): void {
  useEffect(() => {
    void watchTutorial();
    const stop = onCommand(() => followTutorial());
    return () => {
      stop();
      forgetTutorial();
    };
  }, []);

  useEffect(() => {
    if (!tutorialOver()) void refreshTutorial();
  }, [tab]);

  useShown(() => void tutorialShown());
}

/** Something the tutorial offers beside what the step is there to do. */
function Link({
  id,
  label,
  onTap,
  off,
  quiet,
}: {
  id: string;
  label: string;
  onTap: () => void;
  /** Shown, and deaf to taps. */
  off?: boolean;
  quiet?: boolean;
}) {
  const className = quiet ? 'tutorial__link tutorial__link--quiet' : 'tutorial__link';
  return (
    <text
      id={id}
      className={off ? `${className} tutorial__link--off` : className}
      accessibility-element={true}
      accessibility-label={label}
      accessibility-traits="button"
      bindtap={off ? undefined : onTap}
    >
      {label}
    </text>
  );
}
