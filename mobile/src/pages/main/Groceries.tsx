import { useEffect, useRef, useState } from '@lynx-js/react';

import { NetworkError, errorMessage } from '../../lib/api/client.js';
import type { Item } from '../../lib/api/groceries.js';
import { onOfflineChange } from '../../lib/api/reachability.js';
import {
  type Kept,
  check,
  keptGroceries,
  syncGroceries,
  tellChecks,
  waitingChecks,
} from '../../lib/groceries.js';
import { t } from '../../lib/i18n/index.js';
import { useFront } from '../../lib/lifecycle.js';
import { ingredientAmount } from '../../lib/recipe-text.js';
import { Button } from '../../ui/Button.js';
import { EmptyState } from '../../ui/EmptyState.js';
import { Loading } from '../../ui/Loading.js';
import { Meter } from '../../ui/Meter.js';
import { TabPage, type TabProps } from './tab.js';
import './Groceries.css';

/** `quantity` of the item, as a person reads it: `300 g`, `2`. */
function amount(item: Item, quantity: number | undefined): string {
  if (quantity === undefined) return '';
  return ingredientAmount({ name: item.name, quantity, unit: item.unit });
}

/**
 * The groceries of the user, to be read in the shop: what their list takes,
 * the same ingredients added up, by name. An item is checked once it is in
 * the basket, and unchecked to buy it again.
 *
 * They are shown as the device keeps them (`lib/groceries.ts`), then as the
 * api says them, so they are there with or without a connection. An item is
 * checked at once, and the api told behind, in the one request of the tap:
 * what it could not be told waits, and is sent together once it answers
 * again, for the item to be checked on every device. The groceries are read
 * again each time the tab comes in front: the list may have changed.
 */
export function Groceries({ active = true, above }: TabProps) {
  // `null` until the device or the api said them.
  const [items, setItems] = useState<Item[] | null>(null);
  // How many items wait for the api to be told of them.
  const [waiting, setWaiting] = useState(0);
  const [failure, setFailure] = useState<unknown>(null);
  // Only the last thing asked is shown: an answer that comes late is dropped.
  const turn = useRef(0);

  const show = (kept: Kept) => {
    setItems(kept.items);
    setWaiting(kept.waiting);
  };

  // How many times the groceries are being read.
  const syncing = useRef(0);

  /** Tells the api what waits, and shows the groceries as it says them. */
  const sync = () => {
    const asked = ++turn.current;
    syncing.current++;
    syncGroceries().then(
      (kept) => {
        syncing.current--;
        if (asked !== turn.current) return;
        show(kept);
        setFailure(null);
      },
      (err: unknown) => {
        syncing.current--;
        if (asked !== turn.current) return;
        setFailure(err);
        // As the device keeps them, with what was just checked.
        void keptGroceries().then((kept) => {
          if (kept && asked === turn.current) show(kept);
        });
      }
    );
  };

  // Whether the api did not take the last thing it was asked.
  const unsent = useRef(false);
  unsent.current = failure !== null;

  useEffect(() => {
    // What the device keeps is shown at once, until the api answers.
    void keptGroceries().then((kept) => {
      if (kept && turn.current === 1) show(kept);
    });
    sync();
    // The api answers again: it is told what waited.
    return onOfflineChange((offline) => {
      // Unless it is the answer to what is being asked that says so.
      if (!offline && unsent.current && syncing.current === 0) sync();
    });
  }, []);

  // In front again: the list may have changed on another tab or on a screen
  // pushed on top, and an item may have been checked on another device.
  useFront(active, () => {
    if (syncing.current === 0) sync();
  });

  /**
   * Checks `item` here at once, and tells the api: the item alone, the
   * groceries are not read again. What is being read of them is dropped,
   * it is from before the tap.
   */
  const toggle = (item: Item) => {
    const checked = !item.checked;
    const asked = ++turn.current;
    setItems((now) => now?.map((one) => (one.id === item.id ? { ...one, checked } : one)) ?? null);
    const told = (failure: unknown) => async () => {
      const count = await waitingChecks();
      if (asked !== turn.current) return;
      setWaiting(count);
      setFailure(failure);
    };
    void check(item, checked)
      .then(tellChecks)
      .then(told(null), (err: unknown) => told(err)());
  };

  const count = items?.length ?? 0;
  const inBasket = items?.filter((item) => item.checked).length ?? 0;
  // Without a connection the groceries the device keeps are enough to shop.
  const offline = failure instanceof NetworkError && items !== null;

  return (
    <TabPage id="groceries-scroll" above={above}>
      <text className="muted">{t('groceries.hint')}</text>
      {failure !== null && !offline && (
        <view className="failure">
          <text id="groceries-error" className="notice notice--error">
            {errorMessage(failure)}
          </text>
          <Button id="groceries-retry" kind="quiet" label={t('common.retry')} onTap={sync} />
        </view>
      )}
      {offline && (
        <text id="groceries-offline" className="notice groceries__offline">
          {waiting === 0
            ? t('groceries.offline')
            : t(waiting === 1 ? 'groceries.waiting.one' : 'groceries.waiting', { count: waiting })}
        </text>
      )}
      {items !== null && count === 0 && (failure === null || offline) && (
        <EmptyState
          id="groceries-none"
          title={t('groceries.empty.title')}
          text={t('groceries.empty')}
        />
      )}
      {items === null && failure === null && <Loading id="groceries-loading" kind="rows" />}
      {count > 0 && (
        // How far along the shop is.
        <view className="groceries__progress">
          <text id="groceries-count" className="label">
            {t('groceries.in_basket', { checked: inBasket, count })}
          </text>
          <Meter id="groceries-meter" value={inBasket} max={count} />
        </view>
      )}
      {count > 0 && inBasket === count && (
        <text id="groceries-all-in" className="notice notice--done">
          {t('groceries.all_in')}
        </text>
      )}
      {count > 0 && (
        <view id="groceries" className="card">
          {items?.map((item, index) => {
            const bought = amount(item, item.adjusted_quantity ?? item.quantity);
            const calledFor =
              item.adjusted_quantity === undefined ? '' : amount(item, item.quantity);
            // Each part of a checked item says so itself.
            const on = (part: string) => (item.checked ? ` ${part}--checked` : '');
            const state = t(item.checked ? 'groceries.checked' : 'groceries.unchecked');
            return (
              // The whole row, and a tall one: reached with the thumb of the
              // hand that holds the phone, a basket in the other.
              <view
                key={item.id}
                id={`grocery-${item.id}`}
                className={`row grocery${index > 0 ? ' row--divided' : ''}${on('grocery')}`}
                accessibility-element={true}
                accessibility-label={[item.name, bought, state].filter(Boolean).join(', ')}
                accessibility-traits="button"
                bindtap={() => toggle(item)}
              >
                <view className={`grocery__box${on('grocery__box')}`}>
                  {item.checked && <text className="grocery__tick">✓</text>}
                </view>
                <text className={`grocery__name${on('grocery__name')}`}>{item.name}</text>
                {bought !== '' && (
                  <view className="grocery__amounts">
                    <text className={`grocery__amount${on('grocery__amount')}`}>{bought}</text>
                    {calledFor !== '' && (
                      <text className="grocery__called-for">
                        {t('groceries.called_for', { amount: calledFor })}
                      </text>
                    )}
                  </view>
                )}
              </view>
            );
          })}
        </view>
      )}
    </TabPage>
  );
}
