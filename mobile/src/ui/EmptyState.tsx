import { Button } from './Button.js';
import './EmptyState.css';

export interface EmptyStateProps {
  /** Names the sentence; the action is `<id>-action`. */
  id: string;
  /** What there is none of yet, and how some comes. */
  text: string;
  title?: string;
  /** The one thing to do about it. */
  action?: { label: string; onTap: () => void };
}

/** What a screen shows where a list has nothing to show. */
export function EmptyState({ id, text, title, action }: EmptyStateProps) {
  return (
    <view className="empty">
      <view className="blob blob--sun empty__shape" />
      {title && <text className="empty__title">{title}</text>}
      <text id={id} className="empty__text">
        {text}
      </text>
      {action && <Button id={`${id}-action`} label={action.label} onTap={action.onTap} />}
    </view>
  );
}
