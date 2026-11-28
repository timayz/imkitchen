import { t } from '../lib/i18n/index.js';
import './OfflineBanner.css';

/** A line at the top of a screen while the api cannot be reached. */
export function OfflineBanner({ onRetry }: { onRetry: () => void }) {
  return (
    <view id="offline" className="offline">
      <text className="offline__text">{t('offline.banner')}</text>
      <text
        id="offline-retry"
        className="offline__retry"
        accessibility-element={true}
        accessibility-traits="button"
        bindtap={onRetry}
      >
        {t('common.retry')}
      </text>
    </view>
  );
}
