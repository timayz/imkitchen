import { useRef } from '@lynx-js/react';

import { os } from '../lib/device.js';
import { palette, theme } from '../lib/theme.js';
import './TextField.css';

export interface TextFieldProps {
  /** Names the field for the tests and the accessibility tree. */
  id: string;
  label: string;
  /** The text the field starts with. Later values are ignored: see below. */
  value: string;
  onChange: (value: string) => void;
  /**
   * `number` takes digits only, `digit` a decimal separator too; an `email`
   * and a `url` are left as they are typed.
   */
  type?: 'text' | 'password' | 'email' | 'url' | 'number' | 'digit';
  /** Shown in the field while it is empty. */
  placeholder?: string;
  /** Without its label above: a cell of a row, named by its placeholder. */
  bare?: boolean;
  /**
   * A taller field for a text of several lines. Android wraps it and its
   * return key starts a new line; the iOS host only has the one line, which
   * scrolls.
   */
  multiline?: boolean;
  /** The hosts default to 140: always said. */
  maxlength?: number;
  confirmType?: 'done' | 'next' | 'go' | 'search' | 'send';
  onConfirm?: () => void;
  /** Said under the field while nothing is wrong with it. */
  hint?: string;
  /** What is wrong with the field, as the api words it. */
  error?: string;
}

/**
 * A labelled `<input>`, the one both hosts provide. Uncontrolled on purpose:
 * echoing every keystroke back through `value` races the native field (the
 * JS state lags one event behind) and drops or reorders characters. The
 * host keeps the text; `onChange` lifts it.
 */
export function TextField({
  id,
  label,
  value,
  onChange,
  type = 'text',
  placeholder,
  bare,
  multiline,
  maxlength = 255,
  confirmType = 'done',
  onConfirm,
  hint,
  error,
}: TextFieldProps) {
  const initial = useRef(value);
  const area = multiline === true && os() === 'android';
  const classes = ['field__input'];
  if (area) classes.push('field__input--area');
  if (error) classes.push('field__input--invalid');
  return (
    <view className="field">
      {!bare && <text className="field__label">{label}</text>}
      <input
        id={id}
        className={classes.join(' ')}
        accessibility-label={label}
        value={initial.current}
        // `url` is the hosts' own (`LynxInputComponent.kt`, `LynxInput.m`).
        type={type as Exclude<TextFieldProps['type'], 'url'>}
        placeholder={placeholder}
        // Only where the host has it.
        multiline={area ? true : undefined}
        maxlength={maxlength}
        confirm-type={confirmType}
        // Takes a literal colour, not a CSS variable.
        text-color={palette[theme()].ink}
        bindinput={(event) => onChange(event.detail.value)}
        bindconfirm={onConfirm ? () => onConfirm() : undefined}
      />
      {error ? (
        <text className="field__error">{error}</text>
      ) : (
        hint && <text className="field__hint">{hint}</text>
      )}
    </view>
  );
}
