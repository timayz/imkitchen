import { insets } from '../lib/device.js';
import './BottomTabs.css';

export interface Tab<K extends string> {
  key: K;
  label: string;
}

export interface BottomTabsProps<K extends string> {
  tabs: Tab<K>[];
  active: K;
  onSelect: (key: K) => void;
}

/**
 * Sparkling has no native tab bar; this view-based one lives inside the
 * `main` bundle so switching tabs never leaves the container.
 */
export function BottomTabs<K extends string>({ tabs, active, onSelect }: BottomTabsProps<K>) {
  return (
    // The bar floats over the ground: what is under the screen is left to it.
    <view style={{ paddingBottom: `${insets().bottom}px` }}>
      <view className="tabs">
        {tabs.map((tab) => {
          const isActive = tab.key === active;
          return (
            <view
              key={tab.key}
              id={`tab-${tab.key}`}
              className={isActive ? 'tab tab--active' : 'tab'}
              accessibility-element={true}
              accessibility-label={tab.label}
              accessibility-traits="button"
              bindtap={() => onSelect(tab.key)}
            >
              <text
                className={isActive ? 'tab__label tab__label--active' : 'tab__label'}
                text-maxline="1"
              >
                {tab.label}
              </text>
            </view>
          );
        })}
      </view>
    </view>
  );
}
