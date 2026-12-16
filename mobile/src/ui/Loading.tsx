import { t } from '../lib/i18n/index.js';
import './Loading.css';

export interface LoadingProps {
  id: string;
  /**
   * What is on its way, drawn as where it will be: `cards` for recipes with
   * their picture, `rows` for the lines of a list, `page` for a recipe.
   */
  kind: 'cards' | 'rows' | 'page';
}

/**
 * What a screen shows until the device or the api said what there is: the
 * shape of it, so that nothing jumps when it comes.
 */
export function Loading({ id, kind }: LoadingProps) {
  return (
    <view
      id={id}
      className="loading"
      accessibility-element={true}
      accessibility-label={t('common.loading')}
    >
      {kind === 'page' && (
        <>
          <view className="loading__block loading__block--photo" />
          <view className="loading__block loading__block--title" />
          <view className="loading__block loading__block--line" />
          <view className="loading__block loading__block--line loading__block--short" />
        </>
      )}
      {kind === 'cards' &&
        [0, 1].map((place) => (
          <view key={place} className="loading__card">
            <view className="loading__picture" />
            <view className="loading__text">
              <view className="loading__block loading__block--line" />
              <view className="loading__block loading__block--line loading__block--short" />
            </view>
          </view>
        ))}
      {kind === 'rows' && (
        <view className="loading__card loading__card--rows">
          {[0, 1, 2, 3].map((place) => (
            <view key={place} className="loading__row">
              <view className="loading__block loading__block--dot" />
              <view
                className={
                  place % 2 === 0
                    ? 'loading__block loading__block--line'
                    : 'loading__block loading__block--line loading__block--short'
                }
              />
            </view>
          ))}
        </view>
      )}
    </view>
  );
}
