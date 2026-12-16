import { useEffect, useState } from '@lynx-js/react';

import { formatClock, remainingSeconds } from '../../lib/countdown.js';
import { t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { Button } from '../../ui/Button.js';

/** How often the countdown of a running timer is shown anew. */
const TICK_MS = 500;

/**
 * The seconds left of a timer that rings at `rings` (epoch ms), counted
 * again and again while it runs: 0 once it rang. What counts is what shows
 * it, so that a second going by draws a clock again, and not the recipe
 * around it.
 */
function useLeft(rings: number): number {
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    setNow(Date.now());
    if (rings <= Date.now()) return;
    const handle = setInterval(() => {
      setNow(Date.now());
      if (rings <= Date.now()) clearInterval(handle);
    }, TICK_MS);
    return () => clearInterval(handle);
  }, [rings]);

  // Back in front: the countdown stood still while the app was away.
  useShown(() => setNow(Date.now()));

  return remainingSeconds(rings, now);
}

/**
 * The timer of the step that is shown: what is left of it, or that it rang.
 * `late`: the system may ring it late, until the person allows the app to
 * set alarms (`onAllow` shows them where).
 */
export function Timer({
  rings,
  late,
  onAllow,
  onDrop,
}: {
  rings: number;
  late?: boolean;
  onAllow?: () => void;
  onDrop: () => void;
}) {
  const left = useLeft(rings);
  return (
    <view id="cook-timer" className="cook__timer">
      {left > 0 ? (
        <>
          <text className="cook__timer-label">{t('cook.timer.running')}</text>
          <text id="cook-timer-clock" className="cook__clock">
            {formatClock(left)}
          </text>
          <Button id="cook-timer-stop" kind="quiet" label={t('cook.timer.stop')} onTap={onDrop} />
          {late && (
            <>
              <text id="cook-timer-late" className="cook__timer-late">
                {t('cook.timer.late')}
              </text>
              <Button
                id="cook-timer-allow"
                kind="quiet"
                label={t('cook.timer.allow')}
                onTap={() => onAllow?.()}
              />
            </>
          )}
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
            onTap={onDrop}
          />
        </>
      )}
    </view>
  );
}

/** The timer of another step, still running or rung: a line that leads to it. */
export function OtherTimer({
  step,
  rings,
  onGo,
}: {
  step: number;
  rings: number;
  onGo: () => void;
}) {
  const left = useLeft(rings);
  return (
    <text
      id={`cook-timer-${step}`}
      className={left > 0 ? 'cook__other' : 'cook__other cook__other--rung'}
      accessibility-element={true}
      accessibility-traits="button"
      bindtap={onGo}
    >
      {t('cook.timer.other', {
        number: step + 1,
        time: left > 0 ? formatClock(left) : t('cook.timer.rung'),
      })}
    </text>
  );
}
