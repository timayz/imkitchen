/** Build-time configuration, see `source.define` in app.config.ts. */
/** Where the imkitchen api answers, without a trailing slash. */
export const API_BASE_URL: string = __API_BASE_URL__;
/** Where www answers, the public pages of imkitchen, without a trailing slash. */
export const WWW_URL: string = __WWW_URL__;
export const APP_VERSION: string = __APP_VERSION__;
/**
 * Whether the build has what only who builds the app uses: the component
 * gallery (`gallery.lynx.bundle`), and the way to it from the about screen.
 */
export const DEV_TOOLS: boolean = __DEV_TOOLS__;
