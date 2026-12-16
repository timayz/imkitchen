import './Meter.css';

export interface MeterProps {
  id: string;
  /** How much of `max` is done. */
  value: number;
  max: number;
  /** A mark for each of `max` rather than one line: the steps of a recipe. */
  marks?: boolean;
}

/** How far along: the groceries in the basket, the steps of the tutorial, of a recipe. */
export function Meter({ id, value, max, marks }: MeterProps) {
  const done = Math.min(Math.max(value, 0), max);
  if (marks) {
    return (
      <view id={id} className="meter meter--marks" accessibility-element={false}>
        {Array.from({ length: max }, (_, place) => (
          <view
            key={place}
            className={place < done ? 'meter__mark meter__mark--on' : 'meter__mark'}
          />
        ))}
      </view>
    );
  }
  const percent = max > 0 ? Math.round((done / max) * 100) : 0;
  return (
    <view id={id} className="meter" accessibility-element={false}>
      <view className="meter__fill" style={{ width: `${percent}%` }} />
    </view>
  );
}
