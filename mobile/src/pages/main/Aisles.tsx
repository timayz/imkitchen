import { useRef, useState } from '@lynx-js/react';

import { errorMessage, fieldMessage } from '../../lib/api/client.js';
import { AISLES_MAX, AISLE_NAME_MAX, type Aisle, type Item } from '../../lib/api/groceries.js';
import { t } from '../../lib/i18n/index.js';
import { Button } from '../../ui/Button.js';
import { EmptyState } from '../../ui/EmptyState.js';
import { TextField } from '../../ui/TextField.js';
import './Aisles.css';

/** What is said under the control that was tapped, when it was not done. */
function Refusal({ id, failure }: { id: string; failure: unknown }) {
  // What is wrong with the name is said under its field.
  if (fieldMessage(failure, 'name') !== undefined) return null;
  return (
    <text id={id} className="notice notice--error">
      {errorMessage(failure)}
    </text>
  );
}

export interface AislesProps {
  aisles: Aisle[];
  /** Why the last thing asked was not done, when it was not. */
  failure: unknown;
  /** While what was asked is on its way: nothing else is. */
  busy: boolean;
  onMake: (name: string) => Promise<boolean>;
  onRename: (aisle: Aisle, name: string) => void;
  onRemove: (aisle: Aisle) => void;
  /** One place earlier in the store, or one later. */
  onMove: (aisle: Aisle, earlier: boolean) => void;
  onBack: () => void;
}

/**
 * The aisles the user sorts their groceries into, those of the store they
 * shop at: made, renamed, removed and put in the order they walk them, one
 * place at a time. Nothing is guessed: who made none has none.
 *
 * Removing an aisle removes nothing to buy: what was in it is in no aisle
 * again. It is asked twice, the second tap being the one that removes.
 */
export function Aisles({
  aisles,
  failure,
  busy,
  onMake,
  onRename,
  onRemove,
  onMove,
  onBack,
}: AislesProps) {
  // What is typed for each aisle, and for the one to make.
  const names = useRef<Record<string, string>>({});
  const fresh = useRef('');
  // The field of the new aisle is emptied by being made again.
  const [made, setMade] = useState(0);
  // The aisle whose removal waits for its second tap.
  const [removing, setRemoving] = useState<string | null>(null);
  // What was last tapped: what was not done is said there.
  const [target, setTarget] = useState<string | null>(null);

  const ask = (on: string, what: () => void) => {
    if (busy) return;
    setTarget(on);
    setRemoving(null);
    what();
  };

  const make = () => {
    const name = fresh.current.trim();
    if (busy || name === '') return;
    setTarget('new');
    setRemoving(null);
    void onMake(name).then((done) => {
      if (!done) return;
      fresh.current = '';
      setMade((count) => count + 1);
    });
  };

  const failed = (on: string) => (failure !== null && target === on ? failure : null);

  return (
    <>
      <text className="h2">{t('aisles.title')}</text>
      <text className="muted">{t('aisles.hint')}</text>
      {aisles.length === 0 && (
        <EmptyState id="aisles-none" title={t('aisles.empty.title')} text={t('aisles.empty')} />
      )}
      {aisles.map((aisle, index) => {
        const refused = failed(aisle.id);
        const rename = () => {
          const name = (names.current[aisle.id] ?? aisle.name).trim();
          if (name === '' || name === aisle.name) return;
          ask(aisle.id, () => onRename(aisle, name));
        };
        const move = (earlier: boolean) => {
          const off = earlier ? index === 0 : index === aisles.length - 1;
          return (
            <view
              id={`aisle-${aisle.id}-${earlier ? 'up' : 'down'}`}
              className={off ? 'aisle__move aisle__move--off' : 'aisle__move'}
              accessibility-element={true}
              accessibility-label={t(earlier ? 'aisles.up' : 'aisles.down', { name: aisle.name })}
              accessibility-traits="button"
              bindtap={off ? undefined : () => ask(aisle.id, () => onMove(aisle, earlier))}
            >
              <text className="aisle__arrow">{earlier ? '↑' : '↓'}</text>
            </view>
          );
        };
        return (
          <view key={aisle.id} id={`aisle-${aisle.id}`} className="card aisle">
            <TextField
              // Made again once it goes by another name.
              key={aisle.name}
              id={`aisle-${aisle.id}-name`}
              label={t('aisles.name')}
              value={aisle.name}
              onChange={(value) => (names.current[aisle.id] = value)}
              maxlength={AISLE_NAME_MAX}
              onConfirm={rename}
              error={fieldMessage(refused, 'name')}
            />
            <view className="aisle__actions">
              {move(true)}
              {move(false)}
              <Button
                id={`aisle-${aisle.id}-rename`}
                kind="quiet"
                label={t('aisles.rename')}
                onTap={rename}
                disabled={busy}
              />
            </view>
            {removing === aisle.id ? (
              <>
                <text className="muted">{t('aisles.remove.warning')}</text>
                <Button
                  id={`aisle-${aisle.id}-remove-confirm`}
                  kind="danger"
                  label={t('aisles.remove.confirm')}
                  onTap={() => ask(aisle.id, () => onRemove(aisle))}
                  disabled={busy}
                />
              </>
            ) : (
              <Button
                id={`aisle-${aisle.id}-remove`}
                kind="quiet"
                label={t('aisles.remove')}
                onTap={() => setRemoving(aisle.id)}
                disabled={busy}
              />
            )}
            {refused !== null && <Refusal id={`aisle-${aisle.id}-error`} failure={refused} />}
          </view>
        );
      })}
      {aisles.length >= AISLES_MAX ? (
        <text id="aisles-full" className="muted">
          {t('aisles.full')}
        </text>
      ) : (
        <>
          <TextField
            key={`new-${made}`}
            id="aisle-new"
            label={t('aisles.new')}
            value=""
            onChange={(value) => (fresh.current = value)}
            maxlength={AISLE_NAME_MAX}
            onConfirm={make}
            error={fieldMessage(failed('new'), 'name')}
          />
          <Button id="aisle-make" label={t('aisles.make')} onTap={make} disabled={busy} />
          {failed('new') !== null && <Refusal id="aisle-new-error" failure={failed('new')} />}
        </>
      )}
      <Button id="aisles-back" kind="quiet" label={t('aisles.back')} onTap={onBack} />
    </>
  );
}

export interface PlaceProps {
  /** The item to put in an aisle. */
  item: Item;
  aisles: Aisle[];
  /** Why it was not done, when it was not. */
  failure: unknown;
  busy: boolean;
  /** The aisle that was tapped, `null` for none. */
  onPlace: (aisle: string | null) => void;
  onAisles: () => void;
  onBack: () => void;
}

/**
 * Where an item of the groceries is put in one of the aisles, or taken out
 * of any. It is put there once: it is there on every list that calls for
 * it after that, whatever the amount and whatever it is counted in.
 */
export function Place({ item, aisles, failure, busy, onPlace, onAisles, onBack }: PlaceProps) {
  return (
    <>
      <text id="place-title" className="h2">
        {t('place.title', { name: item.name })}
      </text>
      <text className="muted">{t('place.hint')}</text>
      {aisles.map((aisle) => (
        <Button
          key={aisle.id}
          id={`place-${aisle.id}`}
          // The one it is in is told apart.
          kind={item.aisle_id === aisle.id ? 'primary' : 'quiet'}
          label={aisle.name}
          onTap={() => onPlace(aisle.id)}
          disabled={busy}
        />
      ))}
      {item.aisle_id !== undefined && (
        <Button
          id="place-none"
          kind="quiet"
          label={t('groceries.no_aisle')}
          onTap={() => onPlace(null)}
          disabled={busy}
        />
      )}
      {failure !== null && <Refusal id="place-error" failure={failure} />}
      <view className="place__others">
        <Button id="place-back" kind="quiet" label={t('common.cancel')} onTap={onBack} />
        <Button id="place-aisles" kind="quiet" label={t('groceries.aisles')} onTap={onAisles} />
      </view>
    </>
  );
}
