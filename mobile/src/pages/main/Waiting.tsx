import { useEffect, useState } from '@lynx-js/react';

import { t } from '../../lib/i18n/index.js';
import {
  type Refused,
  type Waiting as Waits,
  dismissRefusal,
  onWaitingChange,
  refusedWrites,
} from '../../lib/waiting.js';
import './Waiting.css';

/** The commands the api refused once it was told, until the user read them. */
export function useRefused(): Refused[] {
  const [refused, setRefused] = useState<Refused[]>([]);

  useEffect(() => {
    const read = () => void refusedWrites().then(setRefused);
    read();
    return onWaitingChange(read);
  }, []);

  return refused;
}

/**
 * What was done without a connection, above every tab: how many commands
 * wait for the api to be told (`lib/writes.ts`), and those it refused once
 * it was, each with what it said, until the user has read it.
 */
export function Waiting({ waiting, refused }: { waiting: Waits[]; refused: Refused[] }) {
  const count = waiting.length;
  if (count === 0 && refused.length === 0) return null;

  return (
    <>
      {count > 0 && (
        <text id="writes-waiting" className="notice notice--quiet">
          {t(count === 1 ? 'writes.waiting.one' : 'writes.waiting', { count })}
        </text>
      )}
      {refused.map((one) => (
        <view key={one.id} id={`writes-refused-${one.id}`} className="notice notice--error refused">
          <text className="refused__text">
            {`${t(`writes.refused.${one.kind}`)} ${one.message}`.trim()}
          </text>
          <text
            id={`writes-refused-${one.id}-dismiss`}
            className="refused__dismiss"
            accessibility-element={true}
            accessibility-traits="button"
            bindtap={() => void dismissRefusal(one.id)}
          >
            {t('writes.refused.dismiss')}
          </text>
        </view>
      ))}
    </>
  );
}
