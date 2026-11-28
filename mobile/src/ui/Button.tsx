import './Button.css';

export interface ButtonProps {
  id: string;
  label: string;
  onTap: () => void;
  /** Shown, and deaf to taps: while what it asked for is on its way. */
  disabled?: boolean;
  /**
   * `primary` (the default) is the one thing a screen is there to do;
   * `quiet` anything else it offers, `danger` what cannot be undone.
   */
  kind?: 'primary' | 'quiet' | 'danger';
}

/** Something a screen does when it is tapped. */
export function Button({ id, label, onTap, disabled, kind = 'primary' }: ButtonProps) {
  const className = kind === 'primary' ? 'button' : `button button--${kind}`;
  return (
    <view
      id={id}
      className={disabled ? `${className} button--disabled` : className}
      accessibility-element={true}
      accessibility-label={label}
      accessibility-traits="button"
      bindtap={disabled ? undefined : onTap}
    >
      <text
        className={kind === 'primary' ? 'button__label' : `button__label button__label--${kind}`}
      >
        {label}
      </text>
    </view>
  );
}
