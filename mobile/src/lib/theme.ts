import { hostProps } from './device.js';
import { color } from './tokens.js';

export type Theme = 'light' | 'dark';

/**
 * The system setting as the host reports it; light when it says nothing.
 * Read it while rendering: ReactLynx renders the page again when the host
 * updates its global props.
 */
export function theme(): Theme {
  return hostProps().theme === 'dark' ? 'dark' : 'light';
}

/**
 * Colours for what takes a literal instead of a CSS variable: `tint-color` on
 * `<image>`, `text-color` on `<input>` and the container colours of a scheme
 * (src/lib/nav.ts). They are the design tokens, as styles/tokens.css gives
 * them to the stylesheets.
 */
export const palette: Record<Theme, (typeof color)['light']> = color;
