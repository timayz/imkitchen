import './Button.css';

export interface ButtonProps {
  id: string;
  label: string;
  onTap: () => void;
  /** Shown, and deaf to taps: while what it asked for is on its way. */
  disabled?: boolean;
  /**
   * `primary` (the default) is the one thing a screen is there to do;
   * `quiet` anything else it offers, `sun` what starts or follows the
   * cooking, `danger` what cannot be undone.
   */
  kind?: 'primary' | 'quiet' | 'sun' | 'danger';
  /** Taller, its label larger: what is tapped with a hand that is busy. */
  large?: boolean;
}

/** Something a screen does when it is tapped. */
export function Button({ id, label, onTap, disabled, kind = 'primary', large }: ButtonProps) {
  const shape = large ? 'button button--large' : 'button';
  const className = kind === 'primary' ? shape : `${shape} button--${kind}`;
  const labelClass = kind === 'primary' ? 'button__label' : `button__label button__label--${kind}`;
  return (
    <view
      id={id}
      className={disabled ? `${className} button--disabled` : className}
      accessibility-element={true}
      accessibility-label={label}
      accessibility-traits="button"
      bindtap={disabled ? undefined : onTap}
    >
      <text className={large ? `${labelClass} button__label--large` : labelClass}>{label}</text>
    </view>
  );
}
