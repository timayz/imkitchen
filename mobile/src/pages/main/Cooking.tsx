import { useEffect, useState } from '@lynx-js/react';

import { type Cooking as Left, beingCooked } from '../../lib/cooking.js';
import { t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { push } from '../../lib/nav.js';
import './Cooking.css';

/** A recipe being cooked, and where the user left it. */
export interface Cooked {
  id: string;
  cooking: Left;
}

/**
 * The recipes the user is cooking, as the device keeps them
 * (`lib/cooking.ts`), read again when the container is back in front: the
 * cooking screen may have started, moved or ended one.
 */
export function useCooked(): Cooked[] {
  const [cooked, setCooked] = useState<Cooked[]>([]);

  const load = () => void beingCooked().then(setCooked);

  useEffect(load, []);
  useShown(load);

  return cooked;
}

/**
 * The recipes the user is cooking: each opens its cooking screen on the
 * step they left, with or without a connection. Nothing when they cook
 * nothing.
 */
export function Cooking({ cooked }: { cooked: Cooked[] }) {
  if (cooked.length === 0) return null;

  return (
    <view id="cooking" className="card">
      <text className="label cooking__label">{t('cook.being_cooked')}</text>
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
            <text className="small">
              {t('cook.step_of', { number: cooking.step + 1, count: cooking.steps })}
            </text>
          </view>
          <text className="muted">›</text>
        </view>
      ))}
    </view>
  );
}
