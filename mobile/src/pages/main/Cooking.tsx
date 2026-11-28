import { useEffect, useState } from '@lynx-js/react';

import { type Cooking as Left, beingCooked } from '../../lib/cooking.js';
import { t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { push } from '../../lib/nav.js';
import './Cooking.css';

/**
 * The recipes the user is cooking, as the device keeps them
 * (`lib/cooking.ts`): each opens its cooking screen on the step they left,
 * with or without a connection. Nothing when they cook nothing.
 */
export function Cooking() {
  const [cooked, setCooked] = useState<{ id: string; cooking: Left }[]>([]);

  const load = () => void beingCooked().then(setCooked);

  useEffect(load, []);
  // Back in front: the cooking screen may have started, moved or ended one.
  useShown(load);

  if (cooked.length === 0) return null;

  return (
    <view id="cooking" className="card">
      <text className="cooking__label">{t('cook.being_cooked')}</text>
      {cooked.map(({ id, cooking }) => (
        <view
          key={id}
          id={`cooking-${id}`}
          className="row row--divided"
          accessibility-element={true}
          accessibility-label={`${t('cook.resume')}, ${cooking.title}`}
          accessibility-traits="button"
          bindtap={() => void push('cook', { id })}
        >
          <view className="cooking__body">
            <text className="body" text-maxline="1">
              {cooking.title}
            </text>
            <text className="cooking__step">
              {t('cook.step_of', { number: cooking.step + 1, count: cooking.steps })}
            </text>
          </view>
          <text className="muted">›</text>
        </view>
      ))}
    </view>
  );
}
