import { close, open } from 'sparkling-navigation';

import { pageParams } from './device.js';
import { chosenLocale } from './i18n/index.js';
import { palette, theme } from './theme.js';

/** One per entry in app.config.ts. */
export type Bundle =
  | 'main'
  | 'about'
  | 'recipe'
  | 'recipe-edit'
  | 'recipe-import'
  | 'dish'
  | 'dish-edit'
  | 'meal-pick'
  | 'cook'
  /** Only in a build with the development tools (`DEV_TOOLS`). */
  | 'gallery';

export { pageParams };

/**
 * The address of a container showing `bundle`. Every bundle is its own JS
 * runtime: the language the user chose goes with the address (`lang`), for
 * the screen to be in it from its first render.
 */
export function scheme(bundle: Bundle, params: Record<string, string> = {}): string {
  const dark = theme() === 'dark';
  // What the container shows before the page has rendered.
  const ground = palette[dark ? 'dark' : 'light'].ground;
  const lang = chosenLocale();
  const query = new URLSearchParams({
    bundle: `${bundle}.lynx.bundle`,
    hide_nav_bar: '1',
    // Screens render their own loading states.
    hide_loading: '1',
    screen_orientation: 'portrait',
    container_bg_color: ground,
    loading_bg_color: ground,
    status_font_mode: dark ? 'light' : 'dark',
    ...(lang ? { lang } : {}),
    ...params,
  });
  return `hybrid://lynxview_page?${query.toString()}`;
}

function navigate(bundle: Bundle, params: Record<string, string>, replaceCurrent: boolean) {
  return new Promise<void>((resolve, reject) => {
    open(
      {
        scheme: scheme(bundle, params),
        options: replaceCurrent
          ? { replace: true, replaceType: 'onlyCloseAfterOpenSucceed' }
          : undefined,
      },
      (res) => {
        if (res.code === 1) resolve();
        else reject(new Error(`navigation failed: ${res.msg}`));
      }
    );
  });
}

/** Pushes a new native container on top of the current one. */
export function push(bundle: Bundle, params: Record<string, string> = {}): Promise<void> {
  return navigate(bundle, params, false);
}

/** Opens `bundle` in place of the current container. */
export function replace(bundle: Bundle, params: Record<string, string> = {}): Promise<void> {
  return navigate(bundle, params, true);
}

/** Closes the current container, back to the one below. */
export function back(): void {
  close();
}
