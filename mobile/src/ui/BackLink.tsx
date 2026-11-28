import { t } from '../lib/i18n/index.js';
import { back } from '../lib/nav.js';

/** Closes the screen, back to the one below it. */
export function BackLink({ id, label }: { id: string; label?: string }) {
  return (
    <text
      id={id}
      className="link"
      accessibility-element={true}
      accessibility-traits="button"
      bindtap={back}
    >
      {`‹ ${label ?? t('common.back')}`}
    </text>
  );
}
