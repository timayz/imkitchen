import { setEnabled } from 'sparkling-keep-awake';

/**
 * Keeps the screen on while the cooking screen is shown (methods/keep-awake).
 * A screen that could not be kept on is not said: it is a comfort.
 */
export function setKeepAwake(enabled: boolean): void {
  try {
    setEnabled({ enabled }, () => {});
  } catch {
    // A host without the method: the screen sleeps as it does.
  }
}
