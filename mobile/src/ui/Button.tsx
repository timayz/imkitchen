import './Button.css';

export interface ButtonProps {
  id: string;
  label: string;
  onTap: () => void;
  /** Shown, and deaf to taps: while what it asked for is on its way. */
  disabled?: boolean;
}

/** The one thing a screen is there to do. */
export function Button({ id, label, onTap, disabled }: ButtonProps) {
  return (
    <view
      id={id}
      className={disabled ? 'button button--disabled' : 'button'}
      accessibility-element={true}
      accessibility-label={label}
      accessibility-traits="button"
      bindtap={disabled ? undefined : onTap}
    >
      <text className="button__label">{label}</text>
    </view>
  );
}
