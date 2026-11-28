import type { GlobalProps } from '@lynx-js/types';

/**
 * What the host said about the device and the container. Never null: a page
 * that reads a missing `lynx.__globalProps` throws before its first render
 * and stays blank.
 */
export function hostProps(): GlobalProps {
  return lynx.__globalProps ?? {};
}

export type Os = 'android' | 'ios';

export function os(): Os {
  return hostProps().os === 'ios' ? 'ios' : 'android';
}

/**
 * Space, in px, the page leaves free at the edges of its container. On iOS
 * the container fills the screen, behind the status bar and the home
 * indicator; on Android it sits between the system bars.
 */
export function insets(): { top: number; bottom: number } {
  const props = hostProps();
  return { top: props.topHeight ?? 0, bottom: props.bottomHeight ?? 0 };
}

/**
 * Query parameters the current container was opened with. Sparkling 2.0.1
 * only delivers them through `queryItems` on iOS; on Android the host router
 * injects them as `pageQuery`.
 */
export function pageParams(): Record<string, string> {
  const props = hostProps();
  return { ...(props.queryItems ?? {}), ...(props.pageQuery ?? {}) };
}
