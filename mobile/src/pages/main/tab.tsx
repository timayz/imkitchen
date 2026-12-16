import type { ReactNode } from '@lynx-js/react';

/**
 * What the shell gives each of its tabs. A tab stays as it is once it was
 * shown: the shell only hides it while another is, so that it is found
 * again at once, where it was left.
 */
export interface TabProps {
  /** Whether the tab is the one shown: a hidden one asks the api nothing. */
  active?: boolean;
  /** What the shell shows at the top of every tab, which scrolls with it. */
  above?: ReactNode;
}

/** How many items from the end of a list the page that follows is read. */
export const NEXT_PAGE_AT = 5;

/**
 * A tab that is one scrolling page of its own: what the shell shows above
 * every tab, then what the tab is.
 */
export function TabPage({
  id,
  above,
  children,
}: {
  id: string;
  above?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <scroll-view id={id} className="shell__scroll" scroll-orientation="vertical">
      <view className="content">
        {above}
        {children}
      </view>
    </scroll-view>
  );
}
