import { type ReactNode, useEffect, useRef, useState } from '@lynx-js/react';

import { NetworkError, errorMessage } from '../../lib/api/client.js';
import type { Aisle, Amount, Item } from '../../lib/api/groceries.js';
import { onOfflineChange } from '../../lib/api/reachability.js';
import {
  type Kept,
  addAisle,
  check,
  keptGroceries,
  syncGroceries,
  tellChecks,
  waitingChecks,
} from '../../lib/groceries.js';
import { t } from '../../lib/i18n/index.js';
import { useFront } from '../../lib/lifecycle.js';
import { ingredientAmount } from '../../lib/recipe-text.js';
import { sortedAs, type Write } from '../../lib/waiting.js';
import { say } from '../../lib/writes.js';
import { Button } from '../../ui/Button.js';
import { EmptyState } from '../../ui/EmptyState.js';
import { Loading } from '../../ui/Loading.js';
import { Meter } from '../../ui/Meter.js';
import { Aisles, Place } from './Aisles.js';
import { TabPage, type TabProps } from './tab.js';
import './Groceries.css';

/**
 * How much of `item`, as a person reads it: every amount of it, each in the
 * unit its recipes write (`500 g, 0.5 kg, 2 cups`), nothing when no recipe
 * says. Each is what `of` picks of it.
 */
function amounts(item: Item, of: (amount: Amount) => number | undefined): string {
  return item.amounts
    .map((amount) => {
      const quantity = of(amount);
      if (quantity === undefined) return '';
      return ingredientAmount({ name: item.name, quantity, unit: amount.unit });
    })
    .filter(Boolean)
    .join(', ');
}

/** The items of one aisle, or those in none. */
interface Group {
  /** The id of the aisle, `none` for no aisle. */
  id: string;
  /** What the items are under: nothing for who has no aisle. */
  name?: string;
  items: Item[];
}

/**
 * `items` aisle by aisle, in the order of `aisles`, and last those in no
 * aisle: each keeps the order it came in, by name. An aisle the list takes
 * nothing of is left out.
 */
function byAisle(items: Item[], aisles: Aisle[]): Group[] {
  const groups: Group[] = aisles.map((aisle) => ({ id: aisle.id, name: aisle.name, items: [] }));
  const none: Group = {
    id: 'none',
    name: aisles.length > 0 ? t('groceries.no_aisle') : undefined,
    items: [],
  };
  items.forEach((item) => {
    const group = groups.find((one) => one.id === item.aisle_id) ?? none;
    group.items.push(item);
  });
  return [...groups, none].filter((group) => group.items.length > 0);
}

/**
 * The groceries of the user, to be read in the shop: what their list takes,
 * the same ingredients added up, by name. A thing is one row whatever its
 * recipes count it in, with every amount of it. An item is checked once it
 * is in the basket, and unchecked to buy it again.
 *
 * They are shown as the device keeps them (`lib/groceries.ts`), then as the
 * api says them, so they are there with or without a connection. An item is
 * checked at once, and the api told behind, in the one request of the tap:
 * what it could not be told waits, and is sent together once it answers
 * again, for the item to be checked on every device. The groceries are read
 * again each time the tab comes in front: the list may have changed.
 *
 * Who made aisles of their own reads them aisle by aisle, in the order they
 * walk their store, and last what is in no aisle, so that a new ingredient
 * is seen and can be sorted. The aisles are kept where the groceries are
 * (`Aisles`), and an item is put in one from its row (`Place`): either is
 * shown over the groceries, which stay where they were scrolled to. What is said of the aisles can wait for the api
 * like the rest (`lib/writes.ts`), but for making one.
 */
export function Groceries({ active = true, above }: TabProps) {
  // `null` until the device or the api said them.
  const [items, setItems] = useState<Item[] | null>(null);
  const [aisles, setAisles] = useState<Aisle[]>([]);
  // What the tab shows: the groceries, the aisles, or where an item goes.
  const [view, setView] = useState<'shop' | 'aisles' | { place: string }>('shop');
  // Why the last thing said of the aisles was not done, and whether one is
  // on its way.
  const [refused, setRefused] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  // How many items wait for the api to be told of them.
  const [waiting, setWaiting] = useState(0);
  const [failure, setFailure] = useState<unknown>(null);
  // Only the last thing asked is shown: an answer that comes late is dropped.
  const turn = useRef(0);

  const show = (kept: Kept) => {
    setItems(kept.items);
    setAisles(kept.aisles);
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

  /**
   * Says something of the aisles, and shows the groceries as the device
   * then keeps them, with what waits for the api: answers whether it was
   * done. What is being read of them is dropped, it is from before.
   */
  const sort = async (make: () => Promise<unknown>): Promise<boolean> => {
    const asked = ++turn.current;
    setBusy(true);
    let done = true;
    try {
      await make();
    } catch (err) {
      done = false;
      setRefused(err);
    }
    if (done) setRefused(null);
    const kept = await keptGroceries();
    if (kept && asked === turn.current) show(kept);
    setBusy(false);
    return done;
  };

  const tell = (write: Write) => sort(() => say(write));

  /** Leaves the aisles, or where an item goes, for another of the three. */
  const open = (next: typeof view) => {
    setRefused(null);
    setView(next);
  };

  /** The aisles with `aisle` one place earlier, or one later. */
  const moved = (aisle: Aisle, earlier: boolean): string[] => {
    const ids = aisles.map((one) => one.id);
    const at = ids.indexOf(aisle.id);
    const to = earlier ? at - 1 : at + 1;
    if (at < 0 || to < 0 || to >= ids.length) return ids;
    ids[at] = ids[to]!;
    ids[to] = aisle.id;
    return ids;
  };

  const placing = typeof view === 'object' ? items?.find((item) => item.id === view.place) : null;

  // What is shown over the groceries, which stay as they are under it: they
  // are found again where they were left, an item after the other.
  let over: ReactNode = null;
  if (view === 'aisles' && items !== null) {
    over = (
      <Aisles
        aisles={aisles}
        failure={refused}
        busy={busy}
        onMake={(name) => sort(() => addAisle(name))}
        onRename={(aisle, name) => void tell({ kind: 'aisle.rename', id: aisle.id, name })}
        onRemove={(aisle) => void tell({ kind: 'aisle.remove', id: aisle.id })}
        onMove={(aisle, earlier) => void tell({ kind: 'aisles.order', ids: moved(aisle, earlier) })}
        onBack={() => open('shop')}
      />
    );
  } else if (placing) {
    over = (
      <Place
        item={placing}
        aisles={aisles}
        failure={refused}
        busy={busy}
        onPlace={(aisle) =>
          void tell({ kind: 'item.place', item: placing.id, name: sortedAs(placing), aisle }).then(
            (done) => {
              if (done) open('shop');
            }
          )
        }
        onAisles={() => open('aisles')}
        onBack={() => open('shop')}
      />
    );
  }

  const count = items?.length ?? 0;
  const groups = byAisle(items ?? [], aisles);
  const inBasket = items?.filter((item) => item.checked).length ?? 0;
  // Without a connection the groceries the device keeps are enough to shop.
  const offline = failure instanceof NetworkError && items !== null;

  return (
    <>
      <view className={over === null ? 'shell__tab' : 'shell__tab shell__tab--away'}>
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
                : t(waiting === 1 ? 'groceries.waiting.one' : 'groceries.waiting', {
                    count: waiting,
                  })}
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
          {items !== null && (
            <Button
              id="groceries-aisles"
              kind="quiet"
              label={t(aisles.length > 0 ? 'groceries.aisles' : 'groceries.sort')}
              onTap={() => open('aisles')}
            />
          )}
          {count > 0 && (
            <view id="groceries" className="groceries__aisles">
              {groups.map((group) => (
                <view
                  key={group.id}
                  id={`groceries-aisle-${group.id}`}
                  className="groceries__aisle"
                >
                  {group.name !== undefined && (
                    <text className="groceries__aisle-name">{group.name}</text>
                  )}
                  <view className="card">
                    {group.items.map((item, index) => {
                      const bought = amounts(item, (one) => one.adjusted_quantity ?? one.quantity);
                      const adjusted = item.amounts.some(
                        (one) => one.adjusted_quantity !== undefined
                      );
                      const calledFor = adjusted ? amounts(item, (one) => one.quantity) : '';
                      // Each part of a checked item says so itself.
                      const on = (part: string) => (item.checked ? ` ${part}--checked` : '');
                      const state = t(item.checked ? 'groceries.checked' : 'groceries.unchecked');
                      return (
                        <view
                          key={item.id}
                          className={index > 0 ? 'grocery-line row--divided' : 'grocery-line'}
                        >
                          {/* The whole row but its end, and a tall one: reached with the
                  thumb of the hand that holds the phone, a basket in the
                  other. */}
                          <view
                            id={`grocery-${item.id}`}
                            className={`row grocery${on('grocery')}`}
                            accessibility-element={true}
                            accessibility-label={[item.name, bought, state]
                              .filter(Boolean)
                              .join(', ')}
                            accessibility-traits="button"
                            bindtap={() => toggle(item)}
                          >
                            <view className={`grocery__box${on('grocery__box')}`}>
                              {item.checked && <text className="grocery__tick">✓</text>}
                            </view>
                            <text className={`grocery__name${on('grocery__name')}`}>
                              {item.name}
                            </text>
                            {bought !== '' && (
                              <view className="grocery__amounts">
                                <text className={`grocery__amount${on('grocery__amount')}`}>
                                  {bought}
                                </text>
                                {calledFor !== '' && (
                                  <text className="grocery__called-for">
                                    {t('groceries.called_for', { amount: calledFor })}
                                  </text>
                                )}
                              </view>
                            )}
                          </view>
                          {aisles.length > 0 && (
                            // Where it goes in the store, for who has aisles.
                            <view
                              id={`grocery-${item.id}-place`}
                              className="grocery__place"
                              accessibility-element={true}
                              accessibility-label={t('groceries.place', { name: item.name })}
                              accessibility-traits="button"
                              bindtap={() => open({ place: item.id })}
                            >
                              <text className="grocery__place-mark">⋯</text>
                            </view>
                          )}
                        </view>
                      );
                    })}
                  </view>
                </view>
              ))}
            </view>
          )}
        </TabPage>
      </view>
      {over !== null && (
        <view className="shell__tab">
          <TabPage id="groceries-over-scroll">{over}</TabPage>
        </view>
      )}
    </>
  );
}
