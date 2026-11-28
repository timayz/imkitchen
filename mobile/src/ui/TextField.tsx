import { useRef } from '@lynx-js/react';

import { palette, theme } from '../lib/theme.js';
import './TextField.css';

export interface TextFieldProps {
  /** Names the field for the tests and the accessibility tree. */
  id: string;
  label: string;
  /** The text the field starts with. Later values are ignored: see below. */
  value: string;
  onChange: (value: string) => void;
  type?: 'text' | 'password' | 'email' | 'number';
  /** The hosts default to 140: always said. */
  maxlength?: number;
  confirmType?: 'done' | 'next' | 'go' | 'send';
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
  maxlength = 255,
  confirmType = 'done',
  onConfirm,
  hint,
  error,
}: TextFieldProps) {
  const initial = useRef(value);
  return (
    <view className="field">
      <text className="field__label">{label}</text>
      <input
        id={id}
        className={error ? 'field__input field__input--invalid' : 'field__input'}
        accessibility-label={label}
        value={initial.current}
        type={type}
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
